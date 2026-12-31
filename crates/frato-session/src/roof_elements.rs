//! Roofs that are taken apart into elements: the commands that say where, and what is said about it. How a roof is
//! divided is worked out in `frato-roof`. Specification: `docs/specs/elements.md`, section 3.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec,
};
use frato_geom::{DVec2, DVec3, Frame};
use frato_roof::{
    Around, Covering, Divided, Division, ElementJoint, End, Framing, Gap, Joint, JointName, LaidOn,
    LayerPlace, Member, Note, Obstacle, OpeningKind, OpeningPart, Role, Roof, RoofElement,
    RoofError, RoofLayers, Surface, Wanted as WantedJoint, WayOut, Weights, What, cover, divide,
    elements, frame_around, free_places, in_the_way, sides_alike, sides_may_differ, way_out,
};
use frato_wall::{
    ElementLimits, GroupMark, Layer, LayerRole, MAX_JOINTS, MAX_ROUNDS, RaftersAtJoint,
    RoofJointRules, SHORTEST_ELEMENT, Situation, Weighed, lighter, too_heavy,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::checks::parallel;
use crate::detail_groups::{DetailGroups, note_changed, situation_name};
use crate::detail_use::{Wanted as WantedGroup, is_none, named_detail};
use crate::details::{HEAVIEST, LONGEST, check_limits, text};
use crate::elements::{
    BuiltElement, NEAR_JOINT, OnSlope, PieceOf, TO_DIVIDE_WITH, limits_too_small, no_joint_here,
    too_many_joints, too_near, why_too_large,
};
use crate::floor_elements::{
    Measured, Place, WIDTHS, check_widest, over_limits, set_limits, whole,
};
use crate::group_again::{KEPT, Origin, is_same_group, origin, stays_as, told_values};
use crate::hang::{
    DormerOn, DormerRoom, HandLift, Hang, Laid, THROUGH, called, has_filled_battens, inside,
    is_sound, is_spread, kept, unmade,
};
use crate::insulation::Filled;
use crate::insulation_rooms::dormer_of;
use crate::modules::Module;
use crate::params::{Args, bad};
use crate::recipe::{Motion, Plans};
use crate::roof_openings::{nowhere, roof_with, surface_at};
use crate::roof_plan::RoofPlan;
use crate::roofs::{OF_ROOF, ROOF, ROOFS, change_roofs, chosen_side, roofs_of};
use crate::session::Session;
use crate::specs::{choice, p, spec, t};
use crate::u_value::{as_said, is_air, said};
use crate::wall_plan::WallPlan;
use crate::walls::{count, flag, length, next_number, one_of};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "roof.divide" => session.roof_divide(args),
        "roof.joint" => session.roof_joint(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| (crate::roofs::MODULE.available)(session, id, selection),
};

const OWN: Choice = choice("own", "one for each element", "jedes Element hat einen");
const SHARED: Choice = choice(
    "shared",
    "one for both elements",
    "einer für beide Elemente",
);
const BETWEEN: Choice = choice(
    "between",
    "none, the joint lies between two rafters",
    "keiner, der Stoß liegt zwischen zwei Sparren",
);
const RAFTERS: [Choice; 3] = [OWN, SHARED, BETWEEN];
const RAFTERS_HERE: [Choice; 4] = [
    OWN,
    SHARED,
    BETWEEN,
    choice("none", "as in the whole roof", "wie im ganzen Dach"),
];

pub(crate) const WIDEST: ParamSpec = length(
    "widest",
    "Greatest element width (along the eaves, 0 for any)",
    "Größte Elementbreite (entlang der Traufe, 0 für beliebig)",
);
pub(crate) const WIDTHS_OF_ROOF: ParamSpec = one_of("widths", "Widths", "Breiten", &WIDTHS);
pub(crate) const RAFTERS_AT_JOINT: ParamSpec =
    one_of("rafters", "Rafters at a joint", "Sparren am Stoß", &RAFTERS);

/// The values of a roof that say where it is taken apart, as `roof.divide` and `detail.rule` call them.
pub(crate) static OF_ROOF_JOINTS: [&str; 5] =
    ["widest", "longest", "heaviest", "widths", "rafters"];
/// For so many elements that are too large it is worked out what would help.
const MOST_WAYS_OUT: usize = 3;
/// So `roof.divide` puts a roof together again.
const REMOVE: &str = "remove";

static SPECS: &[CommandSpec] = &[
    spec(
        "roof.divide",
        t("roofelements", "dachelemente"),
        t("Divide roof into elements", "Dach in Elemente teilen"),
        t(
            "Takes roofs apart into elements that are built in the workshop and laid one by one: pieces of a slope from the eaves to the ridge, rafters with all layers. The joints run up the slope, so that no element is wider or heavier than allowed, clear of openings, dormers and hips, and at the same places on both sides of the ridge where both have room for them. Purlins, hip and valley rafters stand before. Every element is an assembly. Without a choice all roofs are meant.",
            "Teilt Dächer in Elemente, die in der Halle gebaut und einzeln verlegt werden: Stücke einer Dachseite von der Traufe bis zum First, Sparren mit allen Schichten. Die Stöße laufen die Dachneigung hinauf, und zwar so, dass kein Element breiter oder schwerer wird als erlaubt, nicht durch Öffnungen, Gauben oder Grate, und auf beiden Seiten des Firsts an denselben Stellen, wenn dort auf beiden Platz ist. Pfetten, Grat- und Kehlsparren stehen vorher. Jedes Element ist eine Baugruppe. Ohne Auswahl sind alle Dächer gemeint.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_ROOF,
            ROOFS,
            WIDEST,
            LONGEST,
            HEAVIEST,
            WIDTHS_OF_ROOF,
            RAFTERS_AT_JOINT,
            text(
                "detail",
                "Detail of the group for the joints (`none` for the usual one)",
                "Detail der Gruppe für die Stöße („ohne“ für das übliche)",
            ),
            flag(REMOVE, "No longer in elements", "Nicht mehr in Elementen"),
        ],
    ),
    spec(
        "roof.joint",
        t("roofjoint", "dachstoß"),
        t("Joint between roof elements", "Dachstoß setzen"),
        t(
            "Puts a joint between two elements into a roof, moves it or takes it away, or says which rafters it has. It runs up the slope from the eaves to the ridge. On the other side of a level ridge it is at the same place if there is room for it and `alone` does not say otherwise. A click goes to the nearest rafter with room for it, a distance is kept as it is. Further joints come only in a roof that was divided into elements.",
            "Setzt einen Stoß zwischen zwei Elementen in ein Dach, verschiebt ihn, nimmt ihn weg oder sagt, welche Sparren er hat. Er läuft von der Traufe bis zum First. Auf der anderen Seite eines waagerechten Firsts liegt er an derselben Stelle, wenn dort Platz ist und „alone“ nichts anderes sagt. Ein Klick meint den nächsten Sparren, an dem Platz ist, ein Abstand gilt genau. Weitere Stöße kommen nur in ein Dach, das in Elemente geteilt wurde.",
        ),
        CommandGroup::Modify,
        None,
        &[
            p(
                "at",
                "Place in the roof",
                "Stelle im Dach",
                ParamKind::Point,
                Fallback::Optional,
            ),
            ROOF,
            count("side", "Number of the side", "Nummer der Seite"),
            length(
                "position",
                "From the left end (of the side, seen from outside)",
                "Abstand vom linken Ende (der Seite, von außen gesehen)",
            ),
            count(
                "joint",
                "Number of the joint to change",
                "Nummer des Stoßes, der sich ändert",
            ),
            one_of(
                "rafters",
                "Rafters at this joint",
                "Sparren an diesem Stoß",
                &RAFTERS_HERE,
            ),
            flag(
                "alone",
                "Only on this side of the ridge",
                "Nur auf dieser Seite des Firsts",
            ),
            flag("remove", "Remove joint", "Stoß entfernen"),
        ],
    ),
];

/// How a roof is taken apart, as it is stored.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub(crate) struct RoofDivision {
    /// Without them there are only the joints that somebody put.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<RoofJointRules>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<RoofJoint>,
    /// The group of details that the rules came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupMark>,
    /// The name of the detail in it, if that is not the usual one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Where somebody wants the slings of its elements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lifts: Vec<HandLift>,
    /// To work out what an earlier version made of it. See [`Division::is_former`].
    #[serde(skip)]
    pub is_former: bool,
}

/// A joint that somebody put.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct RoofJoint {
    pub id: u32,
    /// The number of a side whose slope it parts.
    pub side: u32,
    /// Seen from above; it stays in the house while the eaves move.
    pub at: DVec2,
    /// Without it that of the roof.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rafters: Option<RaftersAtJoint>,
    /// Not on the other side of the ridge, even if it has room there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alone: bool,
}

impl RoofDivision {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a file may hold this. The limits are checked where the roof is divided.
    pub fn is_sound(&self) -> bool {
        let ids: BTreeSet<u32> = self.joints.iter().map(|joint| joint.id).collect();
        self.joints.len() <= MAX_JOINTS
            && ids.len() == self.joints.len()
            && !ids.contains(&0)
            && self.joints.iter().all(|joint| joint.at.is_finite())
            && is_sound(&self.lifts, 4)
    }

    pub fn moved(&mut self, motion: &Motion) -> Option<()> {
        for joint in &mut self.joints {
            joint.at = motion.in_plan(joint.at)?;
        }
        for point in self.lifts.iter_mut().flat_map(|lift| &mut lift.points) {
            *point = motion.in_plan(*point)?;
        }
        Some(())
    }

    fn joint(&self, number: u32) -> Option<&RoofJoint> {
        self.joints.iter().find(|joint| joint.id == number)
    }

    /// What was said for this roof alone and is no longer so with these rules.
    fn by_hand(&self, next: Option<&RoofJointRules>) -> Vec<&'static str> {
        let changed = self.group.as_ref().map(|mark| &mark.changed);
        let Some(own) = &self.rules else {
            let is_removed = changed.is_some_and(|all| all.iter().any(|name| name == REMOVE));
            return Vec::from_iter((is_removed && next.is_some()).then_some(REMOVE));
        };
        let (own, usual) = (roof_joint_values(own), RoofJointRules::default());
        let usual = roof_joint_values(&usual).into_iter();
        let next = next.map(roof_joint_values);
        let all = own.into_iter().zip(usual).enumerate();
        let lost = all.filter(|(at, ((name, value), (_, usual)))| {
            let is_own = match changed {
                Some(changed) => changed.iter().any(|own| own == name),
                None => value != usual,
            };
            let next = next.as_ref().and_then(|next| next.get(*at));
            is_own && next.is_none_or(|(_, next)| next != value)
        });
        lost.map(|(_, ((name, _), _))| name).collect()
    }
}

impl RoofDivision {
    /// Puts back what the roof had and its group only has as every group begins, or not at all, unless it came from this
    /// same group. Returns the names under which it is remembered.
    fn keep_unsaid(&self, next: &mut Option<RoofJointRules>, is_same: bool) -> Vec<String> {
        let mark = self.group.as_ref();
        let usual = RoofJointRules::default();
        let Some(before) = &self.rules else {
            // Somebody put its elements together.
            let is_removed = mark.is_some_and(|mark| mark.changed.iter().any(|own| own == REMOVE));
            if !is_removed || next.is_some_and(|next| next != usual) {
                return Vec::new();
            }
            *next = None;
            return vec![REMOVE.to_owned()];
        };
        let mut rules = next.unwrap_or(usual);
        let has = |rules: &RoofJointRules, other: &RoofJointRules, name: &str| {
            let mut same = *rules;
            keep(other, &mut same, name);
            same == *rules
        };
        let mut kept = Vec::new();
        for name in OF_ROOF_JOINTS {
            if has(before, &rules, name) || !has(&rules, &usual, name) {
                continue;
            }
            if let Some(own) = stays_as(origin(mark, name), is_same, name) {
                keep(before, &mut rules, name);
                kept.push(own);
            }
        }
        if next.is_none() && kept.is_empty() && *before == usual {
            // 0.7.0 did not write down who divided a roof by nothing but the usual limits.
            let from = match origin(mark, WIDEST.name) {
                Origin::Group if is_same => Origin::Hand,
                other => other,
            };
            kept.extend(stays_as(from, is_same, WIDEST.name));
        }
        if next.is_some() || !kept.is_empty() {
            *next = Some(rules);
        }
        kept
    }

    /// What came from the group and is not there with these rules.
    fn gone(&self, next: Option<&RoofJointRules>) -> Option<(String, String)> {
        let own = roof_joint_values(self.rules.as_ref()?).into_iter();
        let usual = roof_joint_values(&RoofJointRules::default());
        let next = next.map_or(usual.clone(), roof_joint_values);
        let gone = own.zip(usual).zip(next).filter(|((own, usual), next)| {
            own != usual && next == usual && origin(self.group.as_ref(), own.0) == Origin::Group
        });
        let names: Vec<&str> = gone.map(|((own, _), _)| own.0).collect();
        told(&names, self.rules.as_ref())
    }

    /// What goes with the group if the roof has none any more.
    fn say_lost(&self, number: u32) -> Option<Message> {
        let mark = self.group.as_ref()?;
        let rules = self.rules.as_ref();
        let usual = roof_joint_values(&RoofJointRules::default());
        let values = rules.map(roof_joint_values).into_iter().flatten();
        let values = values
            .zip(usual)
            .filter(|(own, usual)| own != usual || origin(Some(mark), own.0) == Origin::Hand);
        let names: Vec<&str> = values.map(|(own, _)| own.0).collect();
        let detail = self.detail.as_ref();
        let detail = detail.map(|name| (format!("detail {name}"), format!("Detail {name}")));
        let (en, de): (Vec<_>, Vec<_>) = told(&names, rules).into_iter().chain(detail).unzip();
        (!en.is_empty()).then(|| {
            Message::new(
                format!(
                    "Roof {number} without a group no longer has: {}.",
                    en.join(", ")
                ),
                format!(
                    "Ohne Gruppe hat Dach {number} nicht mehr: {}.",
                    de.join(", ")
                ),
            )
        })
    }
}

/// The rules as `roof.divide` and `detail.rule` take them.
pub(crate) fn roof_joint_values(rules: &RoofJointRules) -> [(&'static str, Value); 5] {
    let limits = rules.limits;
    let widths = if limits.is_full { "full" } else { "even" };
    let rafters = match rules.rafters {
        RaftersAtJoint::Own => OWN.key,
        RaftersAtJoint::Shared => SHARED.key,
        RaftersAtJoint::Between => BETWEEN.key,
    };
    [
        ("widest", json!(limits.widest)),
        ("longest", json!(limits.longest)),
        ("heaviest", json!(limits.heaviest)),
        ("widths", json!(widths)),
        ("rafters", json!(rafters)),
    ]
}

/// Changes the rules as far as the parameters say it.
pub(crate) fn set_roof_joint(rules: &mut RoofJointRules, args: &Args) {
    set_limits(&mut rules.limits, args);
    let rafters = args.choice("rafters").and_then(at_joint);
    rules.rafters = rafters.unwrap_or(rules.rafters);
}

/// Takes one value of other rules over.
fn keep(from: &RoofJointRules, into: &mut RoofJointRules, name: &str) {
    match name {
        "widest" => into.limits.widest = from.limits.widest,
        "longest" => into.limits.longest = from.limits.longest,
        "heaviest" => into.limits.heaviest = from.limits.heaviest,
        "widths" => into.limits.is_full = from.limits.is_full,
        "rafters" => into.rafters = from.rafters,
        _ => {}
    }
}

/// These values of a roof in words, in English and in German.
fn told(names: &[&str], rules: Option<&RoofJointRules>) -> Option<(String, String)> {
    let values = rules.map(roof_joint_values).into_iter().flatten();
    let values = values.map(|(name, value)| (name.to_owned(), value));
    told_values("roof.divide", names, &values.collect())
}

/// Where the joints of a roof are, and what there is to say about them.
#[derive(Default)]
struct Joints {
    found: Divided,
    said: Vec<Message>,
}

/// A roof as it comes out if it is divided by some weight.
#[derive(Default)]
struct Round {
    output: RoofOutput,
    /// By which weight.
    by: f64,
    /// About elements that are larger than wanted.
    notes: Vec<Note>,
    weighed: Vec<Weighed>,
    /// The limits need more joints than there may be.
    are_too_many: bool,
}

/// The timbers and layers of a roof, and its elements if it is taken apart.
#[derive(Debug, Default)]
pub(crate) struct RoofOutput {
    pub framing: Framing,
    pub covering: Covering,
    pub elements: Vec<RoofElement>,
    /// Between them.
    pub joints: Vec<Joint>,
    /// What there is to say about the elements.
    pub said: Vec<Message>,
    /// What of that is about those that are too large.
    pub large: Vec<TooLarge>,
}

/// What was said of an element that is too large and has no room for a joint. What would help takes long to find, so it is
/// worked out only where it is told ([`RoofPlan::say_what_helps`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TooLarge {
    said: Message,
    note: Note,
    element: RoofElement,
    /// The weight that the roof was divided by.
    by: f64,
}

impl RoofPlan {
    /// The joints by hand as `frato-roof` knows them, and those of sides that are gone.
    fn by_hand(&self) -> (Vec<ElementJoint>, Vec<u32>) {
        let (mut known, mut lost) = (Vec::new(), Vec::new());
        for joint in &self.division.joints {
            match self.sides.iter().position(|side| side.id == joint.side) {
                Some(side) => known.push(ElementJoint {
                    id: joint.id,
                    side,
                    at: joint.at,
                    rafters: joint.rafters,
                    alone: joint.alone,
                }),
                None => lost.push(joint.id),
            }
        }
        (known, lost)
    }

    /// Lets `work` have what weighs in the roof.
    fn with_weights<T>(&self, work: impl FnOnce(&Weights) -> T) -> T {
        let timber = self.densities.material(&self.material);
        let timber = timber.unwrap_or(TO_DIVIDE_WITH);
        let of = |layer: Option<&Layer>| layer.map_or(timber, |layer| self.densities.layer(layer));
        let layers = RoofLayers {
            between: self.layers.between.iter().map(as_said).collect(),
            ..self.layers.clone()
        };
        work(&Weights {
            layers: &layers,
            density: &of,
        })
    }

    /// At those that say nothing else.
    fn rafters_at_joints(&self) -> RaftersAtJoint {
        self.division.rules.unwrap_or_default().rafters
    }

    /// How `frato-roof` is to take the roof apart if no element may be heavier than this, and the joints of sides that
    /// are gone.
    fn divided_as(&self, heaviest: f64) -> (Division, Vec<u32>) {
        let (joints, lost) = self.by_hand();
        let division = Division {
            limits: self.division.rules.map(|rules| ElementLimits {
                heaviest,
                ..rules.limits
            }),
            rafters: self.rafters_at_joints(),
            joints,
            is_former: self.division.is_former,
        };
        (division, lost)
    }

    /// None if the roof is not taken apart. `whole` are the surfaces that the timbers are laid under, and `heaviest` is
    /// the weight to divide by.
    fn joints(
        &self,
        whole: &Roof,
        around: &Around,
        heaviest: f64,
    ) -> Result<Option<Joints>, Message> {
        if self.division.rules.is_none() && self.division.joints.is_empty() {
            return Ok(None);
        }
        let (division, lost) = self.divided_as(heaviest);
        let found = self.with_weights(|weights| {
            let plan = self.outline();
            divide(whole, &plan, &self.rules, around, &division, weights)
        });
        let found = found.map_err(|error| self.refusal(error))?;
        let lost = lost.into_iter().map(|joint| {
            Message::new(
                format!(
                    "{}: the side of the joint with the number {joint} is gone. It is left out.",
                    self.title(Language::English)
                ),
                format!(
                    "{}: Die Seite von Stoß {joint} gibt es nicht mehr. Er ist weggelassen.",
                    self.title(Language::German)
                ),
            )
        });
        let notes = found.notes.iter();
        let said = notes.map(|note| self.about_elements(note, None, None));
        Ok(Some(Joints {
            said: said.chain(lost).collect(),
            found,
        }))
    }

    /// The timbers and layers, in elements if they are wanted.
    pub fn output(&self, whole: &Roof) -> Result<RoofOutput, Message> {
        if !self.timbers {
            return Ok(RoofOutput::default());
        }
        let Round {
            mut output,
            by,
            notes,
            ..
        } = self.best_round(whole)?;
        for note in notes {
            let element = match &note {
                Note::ElementTooLarge { element, .. } => *element,
                _ => None,
            };
            let element = element.and_then(|index| output.elements.get(index));
            let said = self.about_elements(&note, element, None);
            output.said.push(said.clone());
            let element = element.filter(|own| !own.has_room && !own.in_way.is_empty());
            output
                .large
                .extend(element.cloned().map(|element| TooLarge {
                    said,
                    note,
                    element,
                    by,
                }));
        }
        Ok(output)
    }

    /// Adds what would help to what is told of elements that are too large.
    pub fn say_what_helps(&self, large: &[TooLarge], told: &mut [Message]) {
        let Ok(whole) = self.whole() else { return };
        let places = told.iter_mut().filter_map(|told| {
            let own = large.iter().find(|own| own.said == *told)?;
            Some((told, own))
        });
        let places: Vec<(&mut Message, &TooLarge)> = places.take(MOST_WAYS_OUT).collect();
        let large: Vec<&TooLarge> = places.iter().map(|(_, own)| *own).collect();
        // Each divides the roof many times.
        let ways = parallel(large.len(), |index| {
            let own = large.get(index)?;
            self.way_out(&whole, &own.element, own.by)
        });
        for ((told, own), way) in places.into_iter().zip(ways) {
            *told = self.about_elements(&own.note, Some(&own.element), way);
        }
    }

    /// What would make an element small enough that is too large and has no room for a joint.
    fn way_out(&self, whole: &Roof, element: &RoofElement, by: f64) -> Option<WayOut> {
        let limits = self.division.rules.unwrap_or_default().limits;
        let (division, _) = self.divided_as(by);
        let dormers = self.dormers_in_roof();
        let (abutments, covers) = (self.abutments(), self.covers());
        let around = self.around(&dormers, &abutments, &covers);
        let plan = self.outline();
        self.with_weights(|weights| {
            let roof = (whole, &plan);
            way_out(
                roof,
                &self.rules,
                &around,
                (&division, limits),
                weights,
                element,
            )
        })
    }

    /// Divided so that as few elements as can be are too heavy with all that is in them.
    fn best_round(&self, whole: &Roof) -> Result<Round, Message> {
        let heaviest = self.division.rules.map_or(0.0, |own| own.limits.heaviest);
        let mut by = heaviest;
        // With all that is in them some may be too heavy yet.
        let mut best: Option<(usize, Round)> = None;
        for _ in 0..MAX_ROUNDS {
            let round = self.divided_by(whole, by)?;
            let over = too_heavy(heaviest, &round.weighed);
            let next = lighter(by, heaviest, &round.weighed).filter(|_| !round.are_too_many);
            if best
                .as_ref()
                .is_none_or(|best| over < best.0 && !round.are_too_many)
            {
                best = Some((over, round));
            }
            match next {
                Some(next) => by = next,
                None => break,
            }
        }
        Ok(best.map(|(_, round)| round).unwrap_or_default())
    }

    fn divided_by(&self, whole: &Roof, heaviest: f64) -> Result<Round, Message> {
        let dormers = self.dormers_in_roof();
        let (abutments, covers) = (self.abutments(), self.covers());
        let alone = self.around(&dormers, &abutments, &covers);
        let refused = |error: RoofError| self.unframed(error, whole);
        let (joints, moved) = match self.joints(whole, &alone, heaviest)? {
            Some(Joints { found, said }) => (Some(found), said),
            None => (None, Vec::new()),
        };
        let around = Around {
            joints: joints.as_ref().map(|own| own.joints.as_slice()),
            ..alone
        };
        let framing = frame_around(whole, &self.rules, &around).map_err(refused)?;
        let plan = self.outline();
        let covering = cover(whole, &plan, &framing, &self.rules, &self.layers, &around);
        let covering = covering.map_err(refused)?;
        let (elements, notes, weighed) = self.with_weights(|weights| {
            let parts = (&framing, &covering);
            let limits = self.division.rules.map(|rules| rules.limits);
            elements(whole, parts, joints.as_ref(), limits, weights)
        });
        let are_too_many = notes
            .iter()
            .any(|note| matches!(note, Note::TooManyElements { .. }));
        let count = self.say_elements(&elements).into_iter();
        let output = RoofOutput {
            said: count.chain(moved).collect(),
            framing,
            covering,
            elements,
            joints: joints.map(|own| own.joints).unwrap_or_default(),
            large: Vec::new(),
        };
        Ok(Round {
            output,
            by: heaviest,
            notes,
            weighed,
            are_too_many,
        })
    }

    /// How far the left end of a side is from that of the surfaces, which run on under a main roof.
    fn behind(&self, side: usize) -> f64 {
        let running = self.outline().running_on(&self.abutments());
        let running = running.ok();
        let far = running.and_then(|plan| plan.outline.corners.get(side).copied());
        far.map_or(0.0, |far| -self.along(side, far))
    }

    /// Where a point is along a side, from its left end as seen from outside.
    fn along(&self, side: usize, point: DVec2) -> f64 {
        self.line(side)
            .map_or(0.0, |(corner, along)| along.dot(point - corner))
    }

    /// The left end of a side as seen from outside, and the way along it.
    fn line(&self, side: usize) -> Option<(DVec2, DVec2)> {
        let nexts = self.corners.iter().cycle().skip(1);
        let (from, to) = self.corners.iter().zip(nexts).nth(side)?;
        Some((*from, (*to - *from).normalize_or_zero()))
    }

    /// The side whose slope lies under a point, and where that is along it.
    fn on_side(&self, whole: &Roof, point: DVec2) -> Option<(usize, f64)> {
        let sides = surface_at(whole, point)?.sides.iter();
        let places = sides.map(|side| {
            let at = self.along(*side, point);
            let nexts = self.corners.iter().cycle().skip(1);
            let ends = self.corners.iter().zip(nexts).nth(*side);
            let length = ends.map_or(0.0, |(from, to)| from.distance(*to));
            // Sides in one line can share a slope.
            let away = (-at).max(at - length).max(0.0);
            (away, *side, at)
        });
        let nearest = places.min_by(|a, b| a.0.total_cmp(&b.0));
        nearest.map(|(_, side, at)| (side, at))
    }

    /// What is in the way of a joint there.
    fn in_way_at(
        &self,
        whole: &Roof,
        joint: WantedJoint,
        place: f64,
    ) -> Result<Vec<Obstacle>, CommandError> {
        let dormers = self.dormers_in_roof();
        let (abutments, covers) = (self.abutments(), self.covers());
        let around = self.around(&dormers, &abutments, &covers);
        let place = place + self.behind(joint.side);
        let in_way = in_the_way(whole, &self.rules, &around, joint, place);
        in_way.map_err(|error| CommandError::Refused(self.refusal(error)))
    }

    /// Where such a joint has room on the slope of its side: everywhere, or just at `wanted`.
    fn free(
        &self,
        whole: &Roof,
        joint: WantedJoint,
        wanted: Option<f64>,
    ) -> Result<Vec<f64>, CommandError> {
        let dormers = self.dormers_in_roof();
        let (abutments, covers) = (self.abutments(), self.covers());
        let around = self.around(&dormers, &abutments, &covers);
        let behind = self.behind(joint.side);
        let wanted = wanted.map(|wanted| wanted + behind);
        let free = free_places(whole, &self.rules, &around, joint, wanted);
        let free = free.map_err(|error| CommandError::Refused(self.refusal(error)))?;
        Ok(free.into_iter().map(|at| at - behind).collect())
    }

    /// The elements as the drawing keeps them.
    pub fn built_elements(&self, whole: &Roof, output: &RoofOutput) -> Vec<BuiltElement> {
        let title = self.title(self.language);
        let mut laid: BTreeMap<usize, Vec<(LayerPlace, String)>> = BTreeMap::new();
        let mut lay = |element: Option<usize>, on: LaidOn, layer: LayerPlace, key: &str| {
            if let Some(element) = element {
                let own = laid.entry(element).or_default();
                own.push((layer, format!("{}/{key}", self.key_of(on))));
            }
        };
        for own in &output.covering.sheets {
            lay(own.element, own.on, own.layer, &own.key);
        }
        for own in &output.covering.battens {
            lay(own.element, own.on, own.layer, &own.key);
        }
        let mut dormers = self.dormers_on(output);
        let all = output.elements.iter().enumerate().map(|(place, element)| {
            let behind = self.behind(element.slope.0);
            let on = laid.remove(&place).unwrap_or_default();
            let members = element.members.iter();
            let members = members.filter_map(|index| output.framing.members.get(*index));
            let members = members.map(|own| self.key_of_member(own));
            let key = format!(
                "{}/{}",
                self.key_of(LaidOn::Side(element.slope)),
                element.name
            );
            let mut hang = self.hang((whole, output), (place, element), (&key, &on));
            hang.dormers = dormers.remove(&place).unwrap_or_default();
            BuiltElement {
                name: format!("{title} / {}", place + 1),
                of: PieceOf::Roof(self.number),
                is_whole: false,
                is_carried: true,
                number: place + 1,
                from: element.from - behind,
                to: element.to - behind,
                along: Some([0.0, element.length]),
                slope: self.on_slope(whole, element),
                weight: element.weight,
                joint: element.joint.and_then(|joint| match joint {
                    JointName::Hand(number) => Some(number),
                    JointName::Limit(_) => None,
                }),
                hang,
                parts: members.chain(on.into_iter().map(|(_, key)| key)).collect(),
                is_unsure: false,
                key,
            }
        });
        all.collect()
    }

    fn on_slope(&self, whole: &Roof, element: &RoofElement) -> Option<OnSlope> {
        let (side, part) = element.slope;
        let mut surfaces = whole.surfaces.iter();
        let own = surfaces.find(|own| own.band == part && own.sides.contains(&side))?;
        let (sin, cos) = own.pitch.sin_cos();
        let up = (own.uphill * cos).extend(sin);
        let along = -own.uphill.perp();
        let lowest = own
            .polygon
            .iter()
            .min_by(|a, b| up.dot(**a).total_cmp(&up.dot(**b)))?;
        let (corner, _) = self.line(side)?;
        let from = corner + along * (element.from - self.behind(side));
        let to = along * along.dot(from - lowest.truncate());
        Some(OnSlope {
            side: self.side_id(side),
            part,
            frame: Frame::new(*lowest + to.extend(0.0), along.extend(0.0), up).ok()?,
        })
    }

    fn key_of_member(&self, member: &Member) -> String {
        let key = member.key.text(|side| self.side_id(side));
        format!("r{}/{key}", self.number)
    }

    /// The rafters of an element that no opening cuts: from the eaves to the ridge, or where the slope ends beside a hip or
    /// a valley.
    fn through<'a>(
        whole: &Roof,
        framing: &'a Framing,
        element: &RoofElement,
    ) -> impl Iterator<Item = &'a Member> {
        let surfaces: Vec<&Surface> = whole
            .surfaces
            .iter()
            .filter(|own| own.band == element.slope.1 && own.sides.contains(&element.slope.0))
            .collect();
        let members = element.members.iter();
        let members = members.filter_map(|index| framing.members.get(*index));
        members.filter(move |own| {
            let middle = own.axis(End::Start).midpoint(own.axis(End::End)).truncate();
            let reach = surfaces.iter().filter_map(|surface| {
                let along = -surface.uphill.perp();
                let corners = surface.polygon.iter().map(|corner| corner.truncate());
                let nexts = corners.clone().cycle().skip(1);
                // Where the line of the rafter goes over the edges of the slope.
                let over = corners.zip(nexts).filter_map(|(a, b)| {
                    let [from, to] = [a, b].map(|end| (end - middle).dot(along));
                    ((from > 0.0) != (to > 0.0))
                        .then(|| surface.uphill.dot(a.lerp(b, from / (from - to))))
                });
                let (low, high) = over.fold((f64::MAX, f64::MIN), |(low, high), at| {
                    (low.min(at), high.max(at))
                });
                (high > low).then_some((high - low) / surface.pitch.cos())
            });
            let reach = reach.fold(0.0, f64::max);
            matches!(own.key.what, What::Rafter(_)) && own.length >= THROUGH * reach
        })
    }

    /// How many windows are in an element. Their headers are parts of it.
    fn windows_in(&self, framing: &Framing, element: &RoofElement) -> usize {
        let members = element.members.iter();
        let members = members.filter_map(|index| framing.members.get(*index));
        let gaps = members.filter_map(|own| match own.key.what {
            What::Opening(Gap::Opening(id), _) => Some(id),
            _ => None,
        });
        let gaps: BTreeSet<u32> = gaps.collect();
        let own = self.openings.iter();
        let own = own.filter(|own| own.kind == OpeningKind::Window && gaps.contains(&own.id));
        own.count()
    }

    /// The dormers by the element that has the most of the timbers around them: that is where they stand.
    fn dormers_on(&self, output: &RoofOutput) -> BTreeMap<usize, Vec<DormerOn>> {
        let mut all: BTreeMap<usize, Vec<DormerOn>> = BTreeMap::new();
        if output.elements.is_empty() || self.dormers.is_empty() {
            return all;
        }
        let mut around: BTreeMap<u32, BTreeMap<usize, usize>> = BTreeMap::new();
        for (place, element) in output.elements.iter().enumerate() {
            let members = element.members.iter();
            for own in members.filter_map(|index| output.framing.members.get(*index)) {
                if let What::Opening(Gap::Dormer(id), _) = own.key.what {
                    *around.entry(id).or_default().entry(place).or_default() += 1;
                }
            }
        }
        for (key, walls) in self.cladding() {
            let id = dormer_of(&key);
            let places = around.get(&id).into_iter().flatten();
            let most = places.max_by_key(|(place, count)| (**count, std::cmp::Reverse(**place)));
            if let Some((place, _)) = most {
                let own = self.dormer_on((id, key), &walls, output);
                all.entry(*place).or_default().push(own);
            }
        }
        all
    }

    fn dormer_on(
        &self,
        (id, key): (u32, String),
        walls: &WallPlan,
        output: &RoofOutput,
    ) -> DormerOn {
        let plan = self.dormers.iter().find(|own| own.id == id);
        let rafters = output.framing.members.iter().filter(|own| {
            matches!(own.key.what, What::Opening(Gap::Dormer(on), OpeningPart::Rafter(_)) if on == id)
        });
        let mut own = DormerOn {
            id,
            title: Message::new(
                self.dormer_title(id, Language::English),
                self.dormer_title(id, Language::German),
            ),
            key,
            rafters: rafters.map(|own| self.key_of_member(own)).collect(),
            has_window: plan.is_some_and(|own| own.window.is_some()),
            rooms: Vec::new(),
            outside: BTreeSet::new(),
            is_unsaid: self.layers.between.is_empty(),
        };
        let between = |filled| DormerRoom {
            layer: None,
            filled,
        };
        let over = |layer: &Layer| {
            let layer = Some(called(layer));
            move |filled| DormerRoom { layer, filled }
        };
        let is_here = |on: LaidOn| matches!(on, LaidOn::Dormer(own, _) if own == id);
        let covering = &output.covering;
        for room in covering.fillings.iter().filter(|room| is_here(room.on)) {
            if let LayerPlace::Between(index) = room.layer
                && let Some(layer) = self.layers.between.get(index)
                && !is_air(said(layer))
            {
                own.rooms
                    .extend(Filled::in_roof(room, said(layer)).map(between));
            }
        }
        let above = self.layers.above.iter().enumerate();
        let above = above.map(|(index, layer)| (LayerPlace::Above(index), Some(layer)));
        let below = self.layers.below.iter().enumerate().rev();
        let below = below.map(|(index, layer)| (LayerPlace::Below(index), Some(layer)));
        // The rafters are between them.
        let rafters = std::iter::once((LayerPlace::Between(0), None));
        let layers: Vec<_> = below.chain(rafters).chain(above).collect();
        let has_parts = |place: LayerPlace| {
            let mut sheets = covering.sheets.iter();
            let mut battens = covering.battens.iter();
            sheets.any(|own| own.layer == place && is_here(own.on))
                || battens.any(|own| own.layer == place && is_here(own.on))
        };
        let are_there = layers.iter();
        let are_there = are_there.map(|(place, layer)| layer.is_none() || has_parts(*place));
        let are_inside = inside(&are_there.collect::<Vec<bool>>());
        for ((place, layer), is_inside) in layers.into_iter().zip(are_inside) {
            let Some(layer) = layer else { continue };
            let rooms = covering.spread.iter();
            let rooms = rooms.filter(|room| room.layer == place && is_here(room.on));
            if has_filled_battens(layer) {
                let rooms = rooms.flat_map(|room| Filled::in_roof(room, &layer.fill));
                own.rooms.extend(rooms.map(between));
            } else if is_spread(layer) && is_inside {
                let rooms = rooms.flat_map(|room| Filled::in_roof(room, said(layer)));
                own.rooms.extend(rooms.map(over(layer)));
            } else if is_spread(layer) && rooms.count() > 0 {
                own.outside.insert(said(layer).trim().to_owned());
            }
        }
        // The walls were built with the roof, so they can be built.
        let Ok(built) = walls.worked_out() else {
            return own;
        };
        let rooms = built.fillings.iter().filter(|room| !is_air(&room.material));
        own.rooms
            .extend(rooms.map(|room| between(Filled::in_wall(room, &room.material))));
        for wall in &walls.set.walls {
            let layers = wall.layers.iter().enumerate();
            let are_there = layers.clone().map(|(index, _)| {
                let mut members = built.members.iter();
                let mut panels = built.panels.iter();
                members.any(|own| own.wall == wall.id && own.layer == index)
                    || panels.any(|own| own.wall == wall.id && own.layer == index)
            });
            let are_inside = inside(&are_there.collect::<Vec<bool>>());
            for ((index, layer), is_inside) in layers.zip(are_inside) {
                own.is_unsaid |= layer.role == LayerRole::Framing && layer.fill.trim().is_empty();
                if !is_spread(layer) {
                    continue;
                }
                let rooms = built.spread.iter();
                let rooms = rooms.filter(|room| room.wall == wall.id && room.layer == index);
                if is_inside {
                    let rooms = rooms.map(|room| Filled::in_wall(room, said(layer)));
                    own.rooms.extend(rooms.map(over(layer)));
                } else if rooms.count() > 0 {
                    own.outside.insert(said(layer).trim().to_owned());
                }
            }
        }
        own
    }

    /// The insulation between the rafters of an element and between its battens.
    fn filled(&self, output: &RoofOutput, element: usize) -> Vec<Filled> {
        let own = output.covering.fillings.iter();
        let own = own.filter(|room| room.element == Some(element) && room.on.slope().is_some());
        let own = own.filter_map(|room| {
            let LayerPlace::Between(index) = room.layer else {
                return None;
            };
            let material = said(self.layers.between.get(index)?);
            (!is_air(material)).then_some((material, room))
        });
        let battens = output.covering.spread.iter();
        let battens =
            battens.filter(|room| room.element == Some(element) && room.on.slope().is_some());
        let battens = battens.filter_map(|room| {
            let layer = self.layer_at(room.layer)?;
            has_filled_battens(layer).then_some((layer.fill.as_str(), room))
        });
        let own = own.chain(battens);
        own.flat_map(|(material, room)| Filled::in_roof(room, material))
            .collect()
    }

    pub(crate) fn layer_at(&self, place: LayerPlace) -> Option<&Layer> {
        match place {
            LayerPlace::Above(index) => self.layers.above.get(index),
            LayerPlace::Between(index) => self.layers.between.get(index),
            LayerPlace::Below(index) => self.layers.below.get(index),
        }
    }

    fn hang(
        &self,
        (whole, output): (&Roof, &RoofOutput),
        (at, element): (usize, &RoofElement),
        (key, on): (&str, &[(LayerPlace, String)]),
    ) -> Hang {
        let Some(slope) = self.on_slope(whole, element) else {
            return Hang::default();
        };
        let out = slope.frame.z();
        let laid = |layers: &[Layer], place: fn(usize) -> LayerPlace, sign: f64, start: f64| {
            let mut behind = start;
            let laid = layers.iter().enumerate().map(|(index, layer)| {
                let middle = behind + layer.thickness / 2.0;
                behind += layer.thickness;
                let own_place = place(index);
                let own = on.iter().filter(|(layer, _)| *layer == own_place);
                let keys: Vec<String> = own.map(|(_, key)| key.clone()).collect();
                let is_sheets = matches!(layer.role, LayerRole::Panel | LayerRole::Boards);
                let rooms = output.covering.spread.iter().filter(|room| {
                    room.layer == own_place && room.element == Some(at) && room.on.slope().is_some()
                });
                let rooms = rooms.filter(|_| is_spread(layer));
                Laid {
                    rooms: rooms
                        .flat_map(|room| Filled::in_roof(room, said(layer)))
                        .collect(),
                    called: called(layer),
                    name: layer.name.clone(),
                    material: layer.material.clone(),
                    thickness: layer.thickness,
                    middle: middle * sign,
                    is_unmade: layer.role == LayerRole::Membrane,
                    is_there: !keys.is_empty(),
                    sheets: if is_sheets { keys } else { Vec::new() },
                }
            });
            laid.collect::<Vec<Laid>>()
        };
        // Up from the upper edge of the rafters.
        let mut layers = laid(
            &self.layers.below,
            LayerPlace::Below,
            -1.0,
            self.rules.rafter.height,
        );
        layers.reverse();
        layers.push(Laid {
            is_there: true,
            ..Laid::default()
        });
        layers.extend(laid(&self.layers.above, LayerPlace::Above, 1.0, 0.0));
        let rafters: Vec<&Member> = Self::through(whole, &output.framing, element).collect();
        let lines = rafters
            .iter()
            .map(|own| [End::Start, End::End].map(|end| own.axis(end).truncate()));
        let lines: Vec<[DVec2; 2]> = lines.collect();
        let members = element.members.iter();
        let members = members.filter_map(|index| output.framing.members.get(*index));
        let members = members.filter(|own| {
            matches!(
                own.role,
                Role::Rafter
                    | Role::HipJack
                    | Role::ValleyJack
                    | Role::CrippleJack
                    | Role::SideRafter
            )
        });
        let tape_on: Vec<String> = members.map(|own| self.key_of_member(own)).collect();
        let (unmade, spread) = unmade(&layers, out);
        Hang {
            across: slope.frame.x(),
            slope: Some(slope.frame.y()),
            origin: slope.frame.point_to_world(DVec3::X * element.from),
            tape_on,
            timbers: rafters.iter().map(|own| self.key_of_member(own)).collect(),
            unmade,
            spread,
            filled: self.filled(output, at),
            is_unsaid: self.layers.between.is_empty(),
            roof_windows: self.windows_in(&output.framing, element),
            heaviest: self.division.rules.map_or(0.0, |own| own.limits.heaviest),
            by_hand: kept(&self.division.lifts, key, &lines),
            ..Hang::default()
        }
    }

    /// That it had the elements of an earlier version until now.
    pub fn say_divided_anew(&self) -> Message {
        Message::new(
            format!(
                "{} comes from an earlier version of the program, which divided it in another way. With this change it gets new elements.",
                self.title(Language::English)
            ),
            format!(
                "{} kommt aus einer früheren Version des Programms, die es anders geteilt hat. Mit dieser Änderung bekommt es neue Elemente.",
                self.title(Language::German)
            ),
        )
    }

    /// How many elements the roof is in, and on which sides.
    fn say_elements(&self, elements: &[RoofElement]) -> Option<Message> {
        if elements.is_empty() {
            return None;
        }
        let mut sides: BTreeMap<usize, usize> = BTreeMap::new();
        for element in elements {
            *sides.entry(element.slope.0).or_default() += 1;
        }
        let list = |on: &str| {
            let sides = sides.iter();
            let sides = sides.map(|(side, count)| format!("{count} {on} {}", self.side_id(*side)));
            sides.collect::<Vec<_>>().join(", ")
        };
        let count = elements.len();
        Some(Message::new(
            format!(
                "{} is in {count} elements: {}.",
                self.title(Language::English),
                list("on side")
            ),
            format!(
                "{} ist in {count} Elemente geteilt: {}.",
                self.title(Language::German),
                list("auf Seite")
            ),
        ))
    }

    /// What is in the way in an element that is too large, and what would help.
    fn why_no_joint(
        &self,
        in_way: &[Obstacle],
        is_tied: bool,
        way: Option<(WayOut, usize)>,
    ) -> (String, String) {
        let (mut en, mut de) = (String::new(), String::new());
        let mut say = |more: (String, String)| {
            en.push_str(&more.0);
            de.push_str(&more.1);
        };
        if !in_way.is_empty() {
            let own = in_way.iter().map(|own| self.as_named(*own));
            let (en, de) = Obstacle::listed(&own.collect::<Vec<_>>());
            say((format!(" In the way: {en}."), format!(" Im Weg: {de}.")));
        }
        if is_tied {
            say((
                " The rafters stand in pairs here, so the joints are at the same places on both sides; with `rafters=between` each side may have its own.".to_owned(),
                " Die Sparren stehen hier in Paaren, darum liegen die Stöße auf beiden Seiten gleich; mit „sparren=keiner“ darf jede Seite eigene haben.".to_owned(),
            ));
        }
        match way {
            None => {}
            Some((
                WayOut::Move {
                    opening, by, joint, ..
                },
                side,
            )) => {
                let joint = whole(joint - self.behind(side));
                let far = whole(by.abs());
                let to = if by > 0.0 {
                    ("right", "rechts")
                } else {
                    ("left", "links")
                };
                say((
                    format!(
                        " If opening {opening} moves by {} to the {}, seen from outside, there is room for a joint at {}.",
                        far.0, to.0, joint.0
                    ),
                    format!(
                        " Rückt Öffnung {opening} um {} nach {}, von außen gesehen, ist bei {} Platz für einen Stoß.",
                        far.1, to.1, joint.1
                    ),
                ));
            }
            Some((WayOut::Limits { widest, heaviest }, _)) => {
                let widest = widest.map(whole);
                let widest = widest.map(|own| {
                    (
                        format!("a width of up to {}", own.0),
                        format!("einer Breite bis {}", own.1),
                    )
                });
                let heaviest = heaviest.map(whole);
                let heaviest = heaviest.map(|own| {
                    (
                        format!("a weight of up to {} kg", own.0),
                        format!("einem Gewicht bis {} kg", own.1),
                    )
                });
                let (own_en, own_de): (Vec<String>, Vec<String>) =
                    widest.into_iter().chain(heaviest).unzip();
                if !own_en.is_empty() {
                    say((
                        format!(" It could stay with {}.", own_en.join(" and ")),
                        format!(" Bleiben könnte es mit {}.", own_de.join(" und ")),
                    ));
                }
            }
        }
        (en, de)
    }

    /// A note about elements with the name of the roof, and what would help.
    fn about_elements(
        &self,
        note: &Note,
        own: Option<&RoofElement>,
        way: Option<WayOut>,
    ) -> Message {
        let (en, de) = (self.title(Language::English), self.title(Language::German));
        match note {
            Note::ElementTooLarge {
                element,
                width,
                weight,
                has_room,
                in_way,
                is_tied,
            } => {
                let number = element.map_or(String::new(), |own| format!(" / {}", own + 1));
                let side = own.map_or(0, |own| self.side_id(own.slope.0));
                let (on, auf) = if side > 0 {
                    (format!(" on side {side}"), format!(" auf Seite {side}"))
                } else {
                    Default::default()
                };
                let limits = self.division.rules.unwrap_or_default().limits;
                let is = over_limits(&[
                    Measured::wide(*width, limits.widest),
                    Measured::heavy(*weight, limits.heaviest),
                ]);
                let room = why_too_large(*has_room);
                let way = way.zip(own.map(|own| own.slope.0));
                let why = self.why_no_joint(in_way, *is_tied, way);
                Message::new(
                    format!("{en}{number}{on} {}{}{}", is.0, room.0, why.0),
                    format!("{de}{number}{auf} {}{}{}", is.1, room.1, why.1),
                )
            }
            Note::TooManyElements { side } => {
                let side = self.side_id(*side);
                let many = limits_too_small();
                Message::new(
                    format!("{en}, side {side}: {}", many.en),
                    format!("{de}, Seite {side}: {}", many.de),
                )
            }
            Note::SlopeTooLong {
                side,
                length,
                longest,
            } => {
                let side = self.side_id(*side);
                let (length, longest) = (whole(*length), whole(*longest));
                Message::new(
                    format!(
                        "{en}: the slope of side {side} is {} long, elements may have {}. A roof is not divided across its rafters.",
                        length.0, longest.0
                    ),
                    format!(
                        "{de}: Die Dachseite {side} ist {} lang, Elemente dürfen {} haben. Quer zu den Sparren wird ein Dach nicht geteilt.",
                        length.1, longest.1
                    ),
                )
            }
            Note::JointMoved {
                joint,
                side,
                from,
                to,
            } => {
                let behind = self.behind(*side);
                let side = self.side_id(*side);
                let from = whole(from - behind);
                match to.map(|to| whole(to - behind)) {
                    Some(to) => Message::new(
                        format!(
                            "{en}: there is no room on side {side} at {} for the joint with the number {joint}. It is at {} now.",
                            from.0, to.0
                        ),
                        format!(
                            "{de}: Für Stoß {joint} ist an Seite {side} bei {} kein Platz. Er liegt jetzt bei {}.",
                            from.1, to.1
                        ),
                    ),
                    None => Message::new(
                        format!(
                            "{en}: there is no room on side {side} at {} for the joint with the number {joint}. It is left out.",
                            from.0
                        ),
                        format!(
                            "{de}: Für Stoß {joint} ist an Seite {side} bei {} kein Platz. Er ist weggelassen.",
                            from.1
                        ),
                    ),
                }
            }
            other => {
                let own = self.remark(other.clone());
                Message::new(format!("{en}: {}", own.en), format!("{de}: {}", own.de))
            }
        }
    }

    /// What the parameters say about the elements; the rest stays, or is as the group has it, or as usual. Returns
    /// what there is to say about the group.
    fn set_division(
        &mut self,
        (groups, usual): (&DetailGroups, ElementLimits),
        args: &Args,
    ) -> Result<Option<Message>, CommandError> {
        let own = &mut self.division;
        if args.flag(REMOVE) == Some(true) {
            own.joints.clear();
            own.detail = None;
            if own.rules.take().is_some() {
                note_changed(&mut own.group, std::iter::once(REMOVE));
            }
            return Ok(None);
        }
        self.needs_timbers()?;
        let chosen = args.text("detail");
        let number = self.number;
        let own = &mut self.division;
        if let Some(name) = chosen {
            own.detail = if is_none(name) {
                None
            } else {
                let owner = (format!("roof {number}"), format!("Dach {number}"));
                let (place, param) = ((&own.group, owner), ("detail", name));
                Some(named_detail(groups, place, &[Situation::RoofJoint], param)?.name)
            };
        }
        let group = own.group.as_ref();
        let group = group.and_then(|mark| groups.by_id(&mark.id));
        let fresh = group.and_then(|group| group.roof_joint(own.detail.as_deref()));
        let mut kept = Vec::new();
        let mut rules = match (own.rules, fresh) {
            (Some(rules), Some(mut fresh)) if chosen.is_some() => {
                // What was said for this roof counts more than any detail.
                let changed = own.group.iter().flat_map(|mark| &mark.changed);
                for name in changed.filter(|name| !name.starts_with(KEPT)) {
                    keep(&rules, &mut fresh, name);
                    if !args.given(name) {
                        kept.push(name.as_str());
                    }
                }
                fresh
            }
            (Some(rules), _) => rules,
            (None, fresh) => fresh.unwrap_or(RoofJointRules {
                limits: usual,
                ..RoofJointRules::default()
            }),
        };
        let said = told(&kept, Some(&rules)).map(|(en, de)| {
            Message::new(
                format!("Roof {number} keeps what was said for it alone: {en}."),
                format!("Dach {number} behält, was nur für dieses Dach gesagt wurde: {de}."),
            )
        });
        if own.rules.is_none()
            && let Some(mark) = &mut own.group
        {
            mark.changed.clear();
        }
        set_roof_joint(&mut rules, args);
        let given = OF_ROOF_JOINTS.into_iter().filter(|name| args.given(name));
        let mut given: Vec<&str> = given.collect();
        if let Some(mark) = own.group.as_mut().filter(|_| chosen.is_some()) {
            mark.changed.retain(|name| !name.starts_with(KEPT));
        }
        if own.rules.is_none() && fresh.is_none() && given.is_empty() {
            // Its group says nothing about elements, so somebody wanted them here.
            given.push(WIDEST.name);
        }
        own.rules = Some(rules);
        note_changed(&mut own.group, given.into_iter());
        Ok(said)
    }

    /// Lets the roof be taken apart as a group of details says, or by itself no more, and tells what goes with
    /// that. Joints that somebody put stay.
    pub fn regroup(&mut self, wanted: &WantedGroup) -> Vec<Message> {
        let own = &mut self.division;
        let number = self.number;
        let group = match wanted {
            WantedGroup::Same => return Vec::new(),
            WantedGroup::None => {
                let said = own.say_lost(number);
                (own.rules, own.group, own.detail) = (None, None, None);
                return Vec::from_iter(said);
            }
            WantedGroup::Group(both) => &both.0,
        };
        let mut said = Vec::new();
        let name = &group.name;
        let mark = own.group.as_ref();
        let is_same = is_same_group(mark, group);
        let said_by_group = group.roof_joint(own.detail.as_deref());
        let usual = group.roof_joint(None);
        let mut rules = said_by_group;
        let mut kept = Vec::new();
        if let Some(chosen) = own.detail.as_ref().filter(|_| said_by_group.is_none()) {
            // What was chosen for this roof stays as it is.
            rules = own.rules.or(usual);
            kept.extend(mark.map(|mark| mark.changed.clone()).unwrap_or_default());
            if usual.is_some() {
                said.push(Message::new(
                    format!(
                        "Roof {number}: {name} has no detail {chosen}. It stays there as it was chosen; “roofelements roof={number} detail=none” takes the usual one."
                    ),
                    format!(
                        "Dach {number}: {name} hat kein Detail {chosen}. Es bleibt dort, wie es gewählt war; „dachelemente dach={number} detail=ohne“ nimmt das übliche."
                    ),
                ));
            }
        } else {
            kept.extend(own.keep_unsaid(&mut rules, is_same));
        }
        let lost = own.by_hand(rules.as_ref());
        if let Some((en, de)) = told(&lost, own.rules.as_ref()) {
            said.push(Message::new(
                format!("Roof {number} has the rules of {name} now. Changed by hand it had: {en}."),
                format!(
                    "Dach {number} hat jetzt die Regeln von {name}. Von Hand geändert war: {de}."
                ),
            ));
        }
        let gone = own.gone(rules.as_ref()).filter(|_| is_same);
        said.extend(gone.map(|(en, de)| {
            Message::new(
                format!("Roof {number} follows {name}, which no longer has: {en}."),
                format!("Dach {number} folgt {name}. Dort gibt es nicht mehr: {de}."),
            )
        }));
        let place = situation_name(Situation::RoofJoint);
        if rules.is_none() {
            said.push(Message::new(
                format!(
                    "The group {name} has no detail for: {}. Roof {number} is not divided by itself.",
                    place.en
                ),
                format!(
                    "Die Gruppe {name} hat kein Detail für: {}. Dach {number} wird nicht von selbst geteilt.",
                    place.de
                ),
            ));
        }
        let is_known = |mark: &GroupMark| (&mark.id, mark.state) == (&group.id, group.state);
        let is_told = !own.group.as_ref().is_some_and(is_known);
        if rules.is_some() && usual.is_none() && is_told {
            said.push(Message::new(
                format!(
                    "The group {name} has no detail for: {}. Roof {number} keeps its elements; “roofelements roof={number} remove=yes” takes them away.",
                    place.en
                ),
                format!(
                    "Die Gruppe {name} hat kein Detail für: {}. Dach {number} behält seine Elemente; „dachelemente dach={number} entfernen=ja“ nimmt sie weg.",
                    place.de
                ),
            ));
        } else if is_told {
            let earlier = OF_ROOF_JOINTS.into_iter();
            let earlier =
                earlier.filter(|name| kept.iter().any(|own| own.strip_prefix(KEPT) == Some(name)));
            let earlier: Vec<&str> = earlier.collect();
            said.extend(told(&earlier, rules.as_ref()).map(|(en, de)| {
                Message::new(
                    format!(
                        "Roof {number} keeps, as {name} says nothing about it: {en}. “roofelements roof={number} remove=yes” takes its elements away."
                    ),
                    format!(
                        "Dach {number} behält, weil {name} dazu nichts sagt: {de}. „dachelemente dach={number} entfernen=ja“ nimmt seine Elemente weg."
                    ),
                )
            }));
        }
        own.rules = rules;
        let mark = own.group.insert(group.mark());
        mark.changed = kept;
        said
    }

    fn needs_timbers(&self) -> Result<(), CommandError> {
        if self.timbers {
            return Ok(());
        }
        Err(bad(
            "roof",
            "the roof has no timbers that could be taken apart; give it some with `rafters` first",
            "Das Dach hat keine Hölzer, die man teilen kann; sie kommen mit „sparren“ dazu",
        ))
    }

    /// Puts a joint into the roof, or the one with this number somewhere else or with other rafters.
    fn put_joint(
        &mut self,
        (number, named): (Option<u32>, u32),
        wanted: &Wanted,
    ) -> Result<u32, CommandError> {
        self.needs_timbers()?;
        let known = number.map(|number| {
            let own = self.division.joint(number).copied();
            own.ok_or_else(|| self.no_joint(number))
        });
        let known = known.transpose()?;
        let whole = self.whole().map_err(CommandError::Refused)?;
        let own_side =
            known.and_then(|joint| self.sides.iter().position(|side| side.id == joint.side));
        let (param, side, mut place) = match wanted.place {
            Some(Place::Pointed(point)) => {
                let (side, at) = self.on_side(&whole, point.truncate()).ok_or_else(nowhere)?;
                ("at", side, at)
            }
            Some(Place::Exact(position)) => {
                let side = wanted.side.or(own_side).ok_or_else(no_side)?;
                ("position", side, position)
            }
            None => {
                let (Some(side), Some(joint)) = (own_side, known) else {
                    return Err(no_place());
                };
                ("rafters", side, self.along(side, joint.at))
            }
        };
        // Those that a joint may part, and those above each other on this side of the ridge.
        let alike = sides_alike(&whole, side, true);
        let beside = sides_alike(&whole, side, false);
        if alike.is_empty() {
            return Err(bad(
                "side",
                "no roof surface rises from this side",
                "Von dieser Seite steigt keine Dachfläche auf",
            ));
        }
        // Whoever points at a joint and says which rafters it has means that one, where it is.
        let mut number = number;
        let mut stays = wanted.place.is_none();
        let mut is_alone = false;
        let has_choice = wanted.rafters.is_some() || wanted.alone.is_some();
        if let (None, true, Some(Place::Pointed(_))) = (number, has_choice, wanted.place) {
            let there = self.joints_there(&whole)?;
            let near = there.iter().map(|joint| {
                let at = self.along(side, joint.at);
                (joint, at, (at - place).abs())
            });
            let is_here = |joint: &Joint| {
                let own = if joint.alone { &beside } else { &alike };
                own.contains(&joint.side)
            };
            let near = near.filter(|(joint, _, away)| is_here(joint) && *away < SHORTEST_ELEMENT);
            if let Some((joint, at, _)) = near.min_by(|a, b| a.2.total_cmp(&b.2)) {
                (place, stays) = (at, true);
                // One by limits that the other side does not have stays on this one.
                let is_opposite = |other: &Joint| {
                    let is_across = alike.contains(&other.side) && !beside.contains(&other.side);
                    is_across && (self.along(side, other.at) - at).abs() < 1.0
                };
                is_alone = joint.alone && !there.iter().any(is_opposite);
                if let JointName::Hand(own) = joint.name {
                    number = Some(own);
                }
            }
        }
        let known = number.and_then(|number| self.division.joint(number));
        let rafters = match wanted.rafters {
            Some(rafters) => rafters,
            None => known.and_then(|joint| joint.rafters),
        };
        let kind = rafters.unwrap_or(self.rafters_at_joints());
        let alone = wanted.alone.or(known.map(|joint| joint.alone));
        let alone = alone.unwrap_or(is_alone);
        let may_differ = self.may_differ_with(number, side, (rafters, alone));
        if wanted.alone == Some(true) && !may_differ && beside != alike {
            return Err(in_pairs());
        }
        let own = WantedJoint {
            side,
            rafters: kind,
            both: !may_differ,
        };

        let others = self.division.joints.iter().filter(|joint| {
            let own = self.sides.iter().position(|side| side.id == joint.side);
            let sides = if joint.alone { &beside } else { &alike };
            Some(joint.id) != number && own.is_some_and(|own| sides.contains(&own))
        });
        let others: Vec<f64> = others.map(|joint| self.along(side, joint.at)).collect();
        let is_near = |at: f64| {
            let mut near = others.iter();
            near.any(|other| (other - at).abs() < SHORTEST_ELEMENT)
        };
        let mut free = self.free(&whole, own, None)?;
        let away = |line: &f64| (line - place).abs();
        // Of two that are as near the first one, whatever is rounded.
        let tenths = |line: &f64| (away(line) * 10.0).round();
        free.sort_by(|a, b| tenths(a).total_cmp(&tenths(b)).then(a.total_cmp(b)));
        let nearest = free.iter().copied().find(|line| !is_near(*line));
        let is_exact = matches!(wanted.place, Some(Place::Exact(_)));
        let here = if is_exact || stays {
            self.free(&whole, own, Some(place))?.first().copied()
        } else {
            None
        };
        let line = free
            .first()
            .copied()
            .filter(|line| away(line) <= NEAR_JOINT);
        let at = here.or(line.filter(|_| !is_exact));
        let Some(at) = at else {
            let in_way = self.in_way_at(&whole, own, place)?;
            return Err(self.no_room(param, place, (nearest, &in_way), own.both));
        };
        if is_near(at) {
            return Err(too_near(param));
        }

        let joints = &self.division.joints;
        if number.is_none() && joints.len() >= MAX_JOINTS {
            return Err(too_many_joints());
        }
        let present = joints.iter().map(|joint| joint.id);
        let id = number.unwrap_or_else(|| next_number(present.chain([named])));
        let (corner, along) = self.line(side).ok_or_else(no_side)?;
        let joint = RoofJoint {
            id,
            side: self.side_id(side),
            at: corner + along * at,
            rafters,
            alone,
        };
        let joints = &mut self.division.joints;
        match joints.iter_mut().find(|own| own.id == id) {
            Some(own) => *own = joint,
            None => joints.push(joint),
        }
        let is_there = |own: &Joint| {
            own.name == JointName::Hand(id)
                && (!own.alone || beside.contains(&own.side))
                && (self.along(side, own.at) - at).abs() < 1.0
        };
        if self.joints_there(&whole)?.iter().any(is_there) {
            Ok(id)
        } else {
            Err(self.no_room(param, at, (nearest, &[]), false))
        }
    }

    /// Whether each side of a ridge may have joints of its own if this one, or a new one, is like that.
    fn may_differ_with(
        &self,
        number: Option<u32>,
        side: usize,
        (rafters, alone): (Option<RaftersAtJoint>, bool),
    ) -> bool {
        let (mut division, _) = self.divided_as(0.0);
        division.joints.retain(|joint| Some(joint.id) != number);
        division.joints.push(ElementJoint {
            id: number.unwrap_or_default(),
            side,
            alone,
            at: DVec2::ZERO,
            rafters,
        });
        sides_may_differ(&self.rules, &division)
    }

    /// What is in the way of a joint, with the numbers that the sides have here.
    fn as_named(&self, what: Obstacle) -> Obstacle {
        what.renumbered(|side| (self.side_id(side) as usize).saturating_sub(1))
    }

    /// `nearest` is the free place that comes next.
    fn no_room(
        &self,
        param: &str,
        at: f64,
        (nearest, in_way): (Option<f64>, &[Obstacle]),
        both: bool,
    ) -> CommandError {
        let at = whole(at);
        let nearest = nearest.map(whole);
        let next = nearest.map_or_else(Default::default, |free| {
            (
                format!("; the nearest place for one is {}", free.0),
                format!("; die nächste freie Stelle ist {}", free.1),
            )
        });
        let own = in_way.iter().map(|own| self.as_named(*own));
        let own: Vec<Obstacle> = own.collect();
        let (en, de) = if own.is_empty() {
            (
                "another joint is too near".to_owned(),
                "ein anderer Stoß ist zu nah".to_owned(),
            )
        } else {
            let (en, de) = Obstacle::listed(&own);
            (format!("in the way: {en}"), format!("im Weg: {de}"))
        };
        let is_gap = |own: &Obstacle| matches!(own, Obstacle::Gap { .. });
        let pairs = if both && own.iter().any(is_gap) {
            (
                "; the rafters stand in pairs, so a joint needs room on both sides of the ridge",
                "; die Sparren stehen in Paaren, darum braucht ein Stoß auf beiden Seiten des Firsts Platz",
            )
        } else {
            Default::default()
        };
        bad(
            param,
            format!(
                "there is no room for a joint at {}; {en}{}{}",
                at.0, pairs.0, next.0
            ),
            format!(
                "Bei {} ist kein Platz für einen Stoß; {de}{}{}",
                at.1, pairs.1, next.1
            ),
        )
    }

    /// The joints where they are now, those by limits too.
    fn joints_there(&self, whole: &Roof) -> Result<Vec<Joint>, CommandError> {
        // Where they are can depend on what the elements weigh in the end.
        let round = self.best_round(whole).map_err(CommandError::Refused)?;
        Ok(round.output.joints)
    }

    /// Takes a joint away that was put there by hand: the one with the number, or the one near the place.
    fn take_joint(&mut self, number: Option<u32>, wanted: &Wanted) -> Result<(), CommandError> {
        if let Some(number) = number {
            let count = self.division.joints.len();
            self.division.joints.retain(|joint| joint.id != number);
            return if self.division.joints.len() < count {
                Ok(())
            } else {
                Err(self.no_joint(number))
            };
        }
        let whole = self.whole().map_err(CommandError::Refused)?;
        let (side, place) = match wanted.place {
            Some(Place::Pointed(point)) => {
                self.on_side(&whole, point.truncate()).ok_or_else(nowhere)?
            }
            Some(Place::Exact(position)) => (wanted.side.ok_or_else(no_side)?, position),
            None => return Err(no_place()),
        };
        let sides = |both: bool| -> BTreeSet<u32> {
            let own = sides_alike(&whole, side, both).into_iter();
            own.map(|side| self.side_id(side)).collect()
        };
        let (alike, here) = (sides(true), sides(false));
        let joints = self.division.joints.iter().enumerate();
        let joints = joints.filter(|(_, joint)| {
            let own = if joint.alone { &here } else { &alike };
            own.contains(&joint.side)
        });
        let away = |joint: &RoofJoint| (self.along(side, joint.at) - place).abs();
        let nearest = joints.min_by(|a, b| away(a.1).total_cmp(&away(b.1)));
        let nearest = nearest.filter(|(_, joint)| away(joint) <= NEAR_JOINT);
        let (index, _) = nearest.ok_or_else(no_joint_here)?;
        self.division.joints.remove(index);
        Ok(())
    }

    fn no_joint(&self, number: u32) -> CommandError {
        let roof = self.number;
        bad(
            "joint",
            format!("roof {roof} has no joint {number} that was put there by hand"),
            format!("Dach {roof} hat keinen von Hand gesetzten Stoß {number}"),
        )
    }
}

/// Where a joint is to be, and with which rafters.
struct Wanted {
    place: Option<Place>,
    /// The place in the outline of the side that is named.
    side: Option<usize>,
    /// Without anything it keeps what it has, and with nothing in it it goes by the roof.
    rafters: Option<Option<RaftersAtJoint>>,
    /// Only on this side of the ridge, or on both; without anything it keeps what it has.
    alone: Option<bool>,
}

/// The rafters that a word means; none for those of the whole roof.
fn at_joint(word: &str) -> Option<RaftersAtJoint> {
    match word {
        "own" => Some(RaftersAtJoint::Own),
        "shared" => Some(RaftersAtJoint::Shared),
        "between" => Some(RaftersAtJoint::Between),
        _ => None,
    }
}

fn no_side() -> CommandError {
    bad(
        "side",
        "say on which side of the roof the distance is measured",
        "Es fehlt, auf welcher Seite des Daches der Abstand gemessen wird",
    )
}

fn no_place() -> CommandError {
    bad(
        "at",
        "point at a roof, or give a side and the distance from its left end",
        "Auf ein Dach zeigen, oder eine Seite und den Abstand von ihrem linken Ende nennen",
    )
}

fn in_pairs() -> CommandError {
    bad(
        "alone",
        "the rafters stand in pairs here, as there is no timber under the ridge or collar ties hold them, so a joint with a rafter lies on both sides; joints between two rafters (`rafters=between` for the whole roof) can lie on one",
        "Die Sparren stehen hier in Paaren, weil ein Holz unter dem First fehlt oder Kehlbalken sie halten. Ein Stoß mit Sparren liegt darum auf beiden Seiten; Stöße zwischen zwei Sparren („sparren=keiner“ für das ganze Dach) können auf einer liegen",
    )
}

/// Takes these roofs apart as the parameters say, or puts them together again. Returns what there is to say about
/// their groups of details.
pub(crate) fn divide_roofs(
    plans: &mut Plans,
    usual: (&DetailGroups, ElementLimits),
    meant: &BTreeSet<u32>,
    args: &Args,
) -> Result<Vec<Message>, CommandError> {
    check_widest(args)?;
    let mut said = Vec::new();
    change_roofs(plans, |roof| {
        if meant.contains(&roof.number) {
            said.extend(roof.set_division(usual, args)?);
        }
        Ok(())
    })?;
    Ok(said)
}

/// All roofs with something to take apart, or all if none has.
pub(crate) fn all_roofs(plans: &Plans) -> BTreeSet<u32> {
    let all = |is_meant: fn(&&RoofPlan) -> bool| -> BTreeSet<u32> {
        let roofs = roofs_of(plans).filter(is_meant);
        roofs.map(|roof| roof.number).collect()
    };
    let framed = all(|roof| roof.timbers);
    if framed.is_empty() {
        all(|_| true)
    } else {
        framed
    }
}

/// The roof of a joint: the one that is named, that lies there, or that has the joint.
fn roof_of_joint(plans: &Plans, args: &Args, joint: Option<u32>) -> Result<u32, CommandError> {
    let Some(joint) = joint.filter(|_| !args.given("roof")) else {
        return roof_with(plans, args, (None, args.vector("at")));
    };
    let having = roofs_of(plans).filter(|roof| roof.division.joint(joint).is_some());
    let having: Vec<u32> = having.map(|roof| roof.number).collect();
    match having.as_slice() {
        [] => Err(bad(
            "joint",
            format!("no roof has a joint {joint} that was put there by hand"),
            format!("Kein Dach hat einen von Hand gesetzten Stoß {joint}"),
        )),
        [roof] => Ok(*roof),
        _ => roof_with(plans, args, (None, args.vector("at"))),
    }
}

impl Session {
    fn roof_divide(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        check_limits(args)?;
        let is_removed = args.flag("remove") == Some(true);
        let chosen = args.elements("elements").unwrap_or_default();
        let meant = if args.given("roof") || !chosen.is_empty() {
            self.meant_roofs(args, true)?
        } else {
            all_roofs(&self.history.state().constructions.plans())
        };
        let groups = self.history.state().details.clone();
        let mut said = Vec::new();
        let fresh = self.usual.elements.of_areas();
        let title = Message::new("Divide roof into elements", "Dach in Elemente teilen");
        let mut outcome = self.edit_plans(title, |plans| {
            said = divide_roofs(plans, (&groups, fresh), &meant, args)?;
            Ok(json!({ "roofs": meant }))
        })?;
        outcome.notes.append(&mut said);
        let all = meant.into_iter().map(PieceOf::Roof).collect();
        self.answer_elements(&mut outcome, &all, is_removed);
        Ok(outcome)
    }

    fn roof_joint(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let is_removed = args.flag("remove") == Some(true);
        let number = args.count("joint");
        let number = number.map(|number| u32::try_from(number).unwrap_or(u32::MAX));
        let position = args.number("position").map(Place::Exact);
        let place = args.vector("at").map(Place::Pointed).or(position);
        let rafters = args.choice("rafters").map(at_joint);
        let alone = args.flag("alone");
        let has_choice = rafters.is_some() || alone.is_some();
        if place.is_none() && !(number.is_some() && (is_removed || has_choice)) {
            return Err(no_place());
        }
        let mut home = 0;
        let title = Message::new("Joint between roof elements", "Dachstoß");
        let mut outcome = self.edit_plans(title, |plans| {
            home = roof_of_joint(plans, args, number)?;
            let named = plans.named.highest_joint('r', home);
            let mut joint = None;
            change_roofs(plans, |roof| {
                if roof.number != home {
                    return Ok(());
                }
                let side = if args.given("side") {
                    chosen_side(roof, args)?
                } else {
                    None
                };
                let wanted = Wanted {
                    place,
                    side,
                    rafters,
                    alone,
                };
                if is_removed {
                    roof.take_joint(number, &wanted)
                } else {
                    joint = Some(roof.put_joint((number, named), &wanted)?);
                    Ok(())
                }
            })?;
            Ok(json!({ "roofs": [home], "joint": joint }))
        })?;
        self.answer_elements(&mut outcome, &BTreeSet::from([PieceOf::Roof(home)]), true);
        Ok(outcome)
    }
}
