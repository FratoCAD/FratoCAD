//! Groups of construction details ("Detailgruppen"): rules for the whole wall and for its situations under
//! one name. This file holds what a group is, those that ship, and what a wall takes from one; the
//! commands are in `details.rs`, the files in `detail_files.rs`. Specification: `docs/specs/details.md`.

use std::collections::BTreeSet;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::LazyLock;

use frato_command::{Language, Message, Text};
use frato_geom::DVec2;
use frato_wall::{
    Backing, BattenRules, BuildUp, Chosen, CornerRules, Details, EndRules, FootBatten,
    FramingRules, GroupMark, JointRules, Layer, LengthBy, Opening, OpeningRules, PanelRules,
    PlateRules, RoofJointRules, Runs, Side, Situation, TeeRules, Wall, WallId, WallSet,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::doc::{lenient, listed};
use crate::group_again::{KEPT, is_same_group, keep_chosen_joint, keep_unsaid};
use crate::specs::t;
use crate::wall_layers;
use crate::window_details::BuiltIn;

/// Most groups in a drawing, and in the profile.
pub(crate) const MAX_GROUPS: usize = 100;
/// Most details for one situation.
pub(crate) const MAX_DETAILS: usize = 20;
/// Longest name of a group or a detail, in characters.
pub(crate) const MAX_NAME: usize = 80;
const MAX_NOTE: usize = 1_000;
/// Most rules that are remembered as changed.
const MAX_CHANGED: usize = 60;

/// What a situation is called.
pub(crate) fn situation_name(situation: Situation) -> Text {
    match situation {
        Situation::End => t("Free end", "Wandende"),
        Situation::Corner => t("Corner", "Ecke"),
        Situation::InnerCorner => t("Inner corner", "Innenecke"),
        Situation::Tee => t("Wall at a wall", "T-Stoß"),
        Situation::Window => t("Window", "Fenster"),
        Situation::Door => t("Door", "Tür"),
        Situation::Joint => t("Joint between elements", "Elementstoß"),
        Situation::RoofJoint => t("Joint between roof elements", "Dachstoß"),
        Situation::Foot => t("Foot", "Wandfuß"),
        Situation::OnWall => t("Wall on a wall", "Wand auf Wand"),
        Situation::Head => t("Head", "Wandkopf"),
        Situation::BattenFloor => t("Fixing batten to floor", "Anschlagholz an Decke"),
        Situation::BattenPlate => t("Fixing batten to bottom plate", "Anschlagholz an Schwelle"),
    }
}

/// The name of a situation in commands and files.
pub(crate) fn situation_key(situation: Situation) -> &'static str {
    match situation {
        Situation::End => "end",
        Situation::Corner => "corner",
        Situation::InnerCorner => "inner_corner",
        Situation::Tee => "tee",
        Situation::Window => "window",
        Situation::Door => "door",
        Situation::Joint => "joint",
        Situation::RoofJoint => "roof_joint",
        Situation::Foot => "foot",
        Situation::OnWall => "on_wall",
        Situation::Head => "head",
        Situation::BattenFloor => "batten_floor",
        Situation::BattenPlate => "batten_plate",
    }
}

pub(crate) fn situation_of(key: &str) -> Option<Situation> {
    Situation::ALL
        .into_iter()
        .find(|situation| situation_key(*situation) == key)
}

/// A group of details.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Group {
    /// Made once and kept through renaming, export and copies: two groups with one name are not the same.
    pub id: String,
    pub name: String,
    /// One more with every change. Those that ship have 0.
    pub state: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The build-ups of a new outer and a new inner wall, if the group has them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inner_layers: Vec<Layer>,
    /// The rules for the whole wall.
    pub framing: FramingRules,
    pub panels: PanelRules,
    pub battens: BattenRules,
    /// Each holds the rules of one situation. The first of a situation is the usual one.
    pub details: Vec<Chosen>,
    /// How windows and house doors are built in, for the details that say so.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub built_in: Vec<BuiltIn>,
}

/// The situation that a detail is for; none if it holds none or several.
pub(crate) fn situation(detail: &Chosen) -> Option<Situation> {
    let mut situations = detail.details.situations();
    match (situations.next(), situations.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

/// One line that can be the name of a file too.
pub(crate) fn is_name(name: &str) -> bool {
    let forbidden = |c: char| c.is_control() || "/\\:*?\"<>|;".contains(c);
    (1..=MAX_NAME).contains(&name.chars().count())
        && name.trim() == name
        && !name.contains(forbidden)
}

/// A number that nobody has yet.
pub(crate) fn fresh_number() -> u64 {
    // Every state of this kind is seeded anew by the operating system.
    RandomState::new().build_hasher().finish().max(1)
}

/// An id that nobody has yet.
pub(crate) fn fresh_id() -> String {
    format!("{:016x}{:016x}", fresh_number(), fresh_number())
}

/// What is wrong with a wall that something was tried on: the wall itself means nothing to anybody.
pub(crate) fn without_wall(error: &frato_wall::WallError) -> Message {
    let bare = |text: String, wall: &str| {
        let text = text.strip_prefix(wall).unwrap_or(&text);
        let mut letters = text.chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        first.chain(letters).collect::<String>()
    };
    Message::new(
        bare(error.to_string(), "wall 1: "),
        bare(error.german(), "Wand 1: "),
    )
}

impl Group {
    /// Whether elements are screwed together by a rule of it.
    pub fn has_screws(&self) -> bool {
        let mut details = self.details.iter();
        details.any(|own| !own.details.screws.is_empty())
    }

    /// Why the group cannot be used, if so. A file may hold anything.
    pub fn refusal(&self) -> Option<Message> {
        let is_id = (1..=64).contains(&self.id.len())
            && self
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let text = |text: &str, most: usize| {
            text.chars().count() <= most && !text.contains(|c: char| c.is_control() && c != '\n')
        };
        let mut layers = self.layers.iter().chain(&self.inner_layers);
        let layers = layers.all(|layer| {
            [&layer.name, &layer.material, &layer.fill]
                .iter()
                .all(|word| text(word, MAX_NAME))
        });
        let mut seen = BTreeSet::new();
        let details = self.details.iter().all(|detail| {
            let own = situation(detail).map(|one| (one, detail.name.to_lowercase()));
            is_name(&detail.name) && own.is_some_and(|own| seen.insert(own))
        });
        if !(is_id && is_name(&self.name) && text(&self.note, MAX_NOTE) && layers && details) {
            return Some(Message::new(
                "Names of groups and details have 1 to 80 characters without / \\ : * ? \" < > | and are not given twice.",
                "Namen von Gruppen und Details haben 1 bis 80 Zeichen ohne / \\ : * ? \" < > | und kommen nicht zweimal vor.",
            ));
        }
        let mut situations = Situation::ALL.into_iter();
        if situations.any(|situation| self.of(situation).count() > MAX_DETAILS) {
            return Some(Message::new(
                format!("There can be up to {MAX_DETAILS} details for one situation."),
                format!("Für eine Stelle kann es bis zu {MAX_DETAILS} Details geben."),
            ));
        }
        let mut wall = self.sample(BuildUp::Outer);
        for detail in &self.details {
            wall.details = detail.details.clone();
            if let Err(error) = frato_wall::check_rules(&wall) {
                return Some(without_wall(&error));
            }
        }
        [BuildUp::Outer, BuildUp::Inner]
            .into_iter()
            .find_map(|which| {
                let set = WallSet {
                    walls: vec![self.sample(which)],
                    ..WallSet::default()
                };
                let error = frato_wall::build(&set).err();
                error.map(|error| without_wall(&error))
            })
    }

    /// The layers of the group for such a wall; none if it leaves them open.
    pub fn layers_of(&self, which: BuildUp) -> Option<&Vec<Layer>> {
        let layers = match which {
            BuildUp::Outer => &self.layers,
            BuildUp::Inner => &self.inner_layers,
        };
        (!layers.is_empty()).then_some(layers)
    }

    /// A wall that is built with this group.
    pub fn sample(&self, which: BuildUp) -> Wall {
        let own = self.layers_of(which).cloned();
        let layers = own.unwrap_or_else(|| vec![Layer::framing(160.0)]);
        let (start, end) = (DVec2::ZERO, DVec2::X * 4_000.0);
        let mut wall = Wall::new(WallId(1), start, end, 2_500.0, Side::Right, layers);
        self.give(&mut wall, &mut []);
        wall
    }

    /// The details for a situation, the usual one first.
    pub fn of(&self, situation: Situation) -> impl Iterator<Item = &Chosen> {
        let own = self.details.iter();
        own.filter(move |detail| self::situation(detail) == Some(situation))
    }

    /// The usual detail of every situation of a wall together.
    pub fn usual(&self) -> Details {
        let mut out = Details::default();
        let of_walls = Situation::ALL.into_iter();
        for situation in of_walls.filter(|one| *one != Situation::RoofJoint) {
            if let Some(first) = self.of(situation).next() {
                out.take(situation, &first.details);
            }
        }
        out
    }

    pub fn find(&self, situations: &[Situation], name: &str) -> Option<&Chosen> {
        let own = || situations.iter().flat_map(|situation| self.of(*situation));
        let exact = own().find(|detail| same_name(&detail.name, name));
        exact.or_else(|| own().find(|detail| is_counterpart(&detail.name, name)))
    }

    /// The place among [`Self::details`] of the one that is called like this, or of the usual one.
    pub fn place_of(&self, situation: Situation, name: Option<&str>) -> Option<usize> {
        let own = match name {
            Some(name) => self.find(&[situation], name),
            None => self.of(situation).next(),
        }?;
        let mut details = self.details.iter();
        details.position(|detail| std::ptr::eq(detail, own))
    }

    /// The rules for the joints in a roof: of the detail with this name, or of the usual one.
    pub fn roof_joint(&self, name: Option<&str>) -> Option<RoofJointRules> {
        let place = self.place_of(Situation::RoofJoint, name)?;
        self.details.get(place)?.details.roof_joint
    }

    pub fn mark(&self) -> GroupMark {
        GroupMark {
            id: self.id.clone(),
            name: self.name.clone(),
            state: self.state,
            ..GroupMark::default()
        }
    }

    /// Lets a wall and its openings be built with this group. A build-up that came from a group follows, one of its
    /// own stays. So do elements and screws that the group says nothing about, unless they came from it, and what was
    /// chosen for one place; if the group has no detail of that name, the answer has it with what is typed for the usual one.
    pub fn give(&self, wall: &mut Wall, openings: &mut [&mut Opening]) -> Vec<(String, Message)> {
        // Where a grid begins is a matter of the place.
        let (studs, sheets) = (wall.framing.start_edge, wall.panels.start_edge);
        wall.framing.clone_from(&self.framing);
        let is_new = wall.panels.length_by != LengthBy::Unsaid;
        wall.panels.clone_from(&self.panels);
        if is_new {
            lengths_by_wall(&mut wall.panels);
        }
        wall.battens.clone_from(&self.battens);
        wall.framing.start_edge = studs;
        wall.panels.start_edge = sheets;
        wall.battens.start_edge = studs;
        let old = std::mem::replace(&mut wall.details, self.usual());
        let was = wall.group.take();
        let mut mark = self.mark();
        let is_same = is_same_group(was.as_ref(), self);
        mark.changed = keep_unsaid(&old, &mut wall.details, was.as_ref(), is_same);
        let which = was.as_ref().and_then(|mark| mark.build_up);
        if let Some(layers) = which.and_then(|which| self.layers_of(which)) {
            let old = std::mem::replace(&mut wall.layers, layers.clone());
            wall_layers::carry_fixings(&old, &mut wall.layers);
            mark.build_up = which;
        }
        let old_joint = wall.joint_detail.clone();
        let mut unknown = Vec::new();
        let mut again = |own: &mut Option<Chosen>, situations: &[Situation], usual: Message| {
            let Some(chosen) = own else {
                return;
            };
            match self.find(situations, &chosen.name) {
                Some(present) => chosen.clone_from(present),
                None => unknown.push((chosen.name.clone(), usual)),
            }
        };
        let id = wall.id.0;
        let of_start = Message::new(
            format!("walldata {id} start_detail=none"),
            format!("wanddaten {id} detail_anfang=ohne"),
        );
        let of_end = Message::new(
            format!("walldata {id} end_detail=none"),
            format!("wanddaten {id} detail_ende=ohne"),
        );
        again(&mut wall.start_detail, &AT_ENDS, of_start);
        again(&mut wall.end_detail, &AT_ENDS, of_end);
        let of_joints = Message::new(
            format!("elements wall={id} detail=none"),
            format!("elemente wand={id} detail=ohne"),
        );
        again(&mut wall.joint_detail, &[Situation::Joint], of_joints);
        let new_joint = wall.joint_detail.as_mut();
        let kept = keep_chosen_joint(old_joint.as_ref(), new_joint, was.as_ref(), is_same);
        for name in kept {
            if !mark.changed.contains(&name) {
                mark.changed.push(name);
            }
        }
        wall.group = Some(mark);
        for opening in openings {
            let (situation, id) = (in_opening(opening), opening.id.0);
            let usual = Message::new(
                format!("opening opening={id} detail=none"),
                format!("öffnung öffnung={id} detail=ohne"),
            );
            again(&mut opening.detail, &[situation], usual);
        }
        unknown
    }

    /// Takes the rules, and the layers, of a wall for its own. Its details keep their names, and those
    /// that are not the usual ones stay.
    pub fn learn(&mut self, wall: &Wall, language: Language) {
        self.framing.clone_from(&wall.framing);
        self.panels.clone_from(&wall.panels);
        if self.panels.length_by == LengthBy::Wall {
            // Every new wall does so by itself.
            self.panels.length_by = LengthBy::Unsaid;
        }
        self.panels.lengths.clear();
        self.battens.clone_from(&wall.battens);
        let usual = FramingRules::default().start_edge;
        self.framing.start_edge = usual;
        self.panels.start_edge = usual;
        self.battens.start_edge = usual;
        let mut layers = wall.layers.clone();
        for layer in &mut layers {
            // Under a roof they follow it, and what reaches over a floor does so at that wall alone.
            let fixing = layer.fixing.take();
            *layer = Layer::new(&layer.name, layer.thickness, &layer.material, layer.role)
                .filled(&layer.fill);
            layer.fixing = fixing;
        }
        match wall.group.as_ref().and_then(|mark| mark.build_up) {
            Some(BuildUp::Inner) => self.inner_layers = layers,
            _ => self.layers = layers,
        }
        let all = Details::all_of(wall);
        for one in Situation::ALL {
            let details = all.only(one);
            if details.is_empty() {
                continue;
            }
            let mut own = self.details.iter_mut();
            match own.find(|detail| situation(detail) == Some(one)) {
                Some(first) => first.details = details,
                None => self.details.push(Chosen {
                    name: situation_name(one).get(language).to_owned(),
                    details,
                }),
            }
        }
    }

    /// Whether two groups say the same; id, name and state do not count.
    pub fn is_alike(&self, other: &Self) -> bool {
        let bare = |group: &Self| Self {
            id: String::new(),
            name: String::new(),
            state: 0,
            ..group.clone()
        };
        bare(self) == bare(other)
    }
}

/// Lets the sheets of a new wall be as long as it needs, unless somebody gave their length.
pub(crate) fn lengths_by_wall(rules: &mut PanelRules) {
    let is_usual = rules.sheet_length == PanelRules::default().sheet_length;
    if rules.length_by == LengthBy::Unsaid && is_usual {
        rules.length_by = LengthBy::Wall;
    }
}

/// The situations that can be at an end of a wall.
pub(crate) const AT_ENDS: [Situation; 4] = [
    Situation::End,
    Situation::Corner,
    Situation::InnerCorner,
    Situation::Tee,
];

pub(crate) fn in_opening(opening: &Opening) -> Situation {
    match opening.kind {
        frato_wall::OpeningKind::Window => Situation::Window,
        frato_wall::OpeningKind::Door => Situation::Door,
    }
}

/// People do not think of capitals when they type a name.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Remembers that rules of a wall or a roof are no longer those of its group.
pub(crate) fn note_changed(
    mark: &mut Option<GroupMark>,
    rules: impl Iterator<Item = &'static str>,
) {
    if let Some(mark) = mark {
        for rule in rules {
            // What came from an earlier group is by hand from now on.
            mark.changed
                .retain(|own| own.strip_prefix(KEPT) != Some(rule));
            if mark.changed.len() < MAX_CHANGED && !mark.changed.iter().any(|own| own == rule) {
                mark.changed.push(rule.to_owned());
            }
        }
    }
}

/// The groups of a drawing, and the one that new walls are built with.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct DetailGroups {
    pub groups: Vec<Group>,
    /// By its id.
    pub chosen: Option<String>,
}

impl DetailGroups {
    pub fn by_id(&self, id: &str) -> Option<&Group> {
        self.groups.iter().find(|group| group.id == id)
    }

    pub fn by_name(&self, name: &str) -> Option<&Group> {
        self.groups
            .iter()
            .find(|group| same_name(&group.name, name))
    }

    /// The group as it would be in this drawing: with another name if a different group has its name.
    pub fn named(&self, mut group: Group) -> Group {
        if let Some(own) = self.by_id(&group.id) {
            // It may have been given its name here for that reason.
            let taken = self.by_name(&group.name);
            if taken.is_some_and(|taken| taken.id != own.id) {
                group.name.clone_from(&own.name);
            }
            return group;
        }
        if self.by_name(&group.name).is_some() {
            let stem: String = group.name.chars().take(MAX_NAME - 6).collect();
            let stem = stem.trim_end();
            let names = (2..).map(|number| format!("{stem} ({number})"));
            let mut free = names.filter(|name| self.by_name(name).is_none());
            group.name = free.next().unwrap_or(group.name);
        }
        group
    }

    /// Puts a group in, in the place of the one with its id.
    pub fn put(&mut self, group: Group) {
        match self.groups.iter_mut().find(|own| own.id == group.id) {
            Some(own) => *own = group,
            None => self.groups.push(group),
        }
    }

    pub fn to_file(&self) -> Value {
        if *self == Self::default() {
            return Value::Null;
        }
        let mut value = Map::new();
        value.insert("groups".into(), listed(self.groups.iter()));
        if let Some(chosen) = &self.chosen {
            value.insert("chosen".into(), json!(chosen));
        }
        Value::Object(value)
    }

    /// Entries that cannot be used are dropped.
    pub fn from_file(value: &Value) -> Self {
        let mut all = Self::default();
        let list = value.get("groups").unwrap_or(&Value::Null);
        let groups: Vec<Group> = lenient(list);
        for group in groups.into_iter().filter(|g| g.refusal().is_none()) {
            let is_known = all.by_id(&group.id).is_some() || all.by_name(&group.name).is_some();
            if !is_known && all.groups.len() < MAX_GROUPS {
                all.groups.push(group);
            }
        }
        let chosen = value.get("chosen").and_then(Value::as_str);
        all.chosen = chosen
            .filter(|id| all.by_id(id).is_some())
            .map(str::to_owned);
        all
    }
}

/// A group that comes with the program.
struct Shipped {
    id: &'static str,
    name: Text,
    note: Text,
    /// As `wall_layers::read` takes them: of an outer and of an inner wall.
    layers: Text,
    inner_layers: Text,
    rules: fn() -> (FramingRules, Details),
    /// Has a second detail for joints between elements, in which nothing ends in one line.
    is_lapped: bool,
}

/// The second detail for joints. The sources are in the specification, section 5.
const LAPPED: Text = t("Lapped joint", "Elementstoß versetzt");

fn lapped() -> JointRules {
    JointRules {
        sheet_lap_inside: 27.0,
        plate_lap: 600.0,
        ..JointRules::default()
    }
}

const INNER: Text = t(
    "panel 12.5 Gypsum fibre board; studs 120 C24; panel 12.5 Gypsum fibre board",
    "platte 12.5 Gipsfaserplatte; ständer 120 C24; platte 12.5 Gipsfaserplatte",
);

/// Beside every wall on a floor of timber, and nowhere else: a carpenter's answer, December 2026.
fn on_floors() -> FootBatten {
    FootBatten {
        only_on_floor: true,
        ..FootBatten::default()
    }
}

/// Sizes are usual ones and no structural proof. The sources are in the specification, section 5.
const SHIPPED: [Shipped; 3] = [
    Shipped {
        id: "fratocad-frame-160",
        name: t("Timber frame 160", "Holzrahmen 160"),
        note: t(
            "Outer wall with a stud lying flat in the corner as nailing base. The sizes are usual ones and have to be checked.",
            "Außenwand mit flach liegendem Ständer als Nagelbasis in der Ecke. Die Querschnitte sind übliche Maße und zu prüfen.",
        ),
        layers: t(
            "panel 15 OSB/3; studs 160 C24 + Mineral wool 035; panel 15 Gypsum fibre board; counterbattens 40 C24",
            "platte 15 OSB/3; ständer 160 C24 + Mineralwolle 035; platte 15 Gipsfaserplatte; konterlattung 40 C24",
        ),
        inner_layers: INNER,
        rules: || {
            let frame = OpeningRules::default();
            (
                FramingRules::default(),
                Details {
                    end: Some(EndRules::default()),
                    corner: Some(corner(Backing::Flat, 40.0)),
                    inner_corner: Some(tee(Backing::Pair, 30.0)),
                    tee: Some(tee(Backing::Pair, 30.0)),
                    window: Some(frame),
                    door: Some(frame),
                    joint: Some(JointRules::default()),
                    foot: Some(PlateRules::default()),
                    foot_batten: Some(on_floors()),
                    head: Some(PlateRules {
                        pieces: 2,
                        ..PlateRules::default()
                    }),
                    ..Details::default()
                },
            )
        },
        is_lapped: true,
    },
    Shipped {
        id: "fratocad-frame-200",
        name: t("Timber frame 200", "Holzrahmen 200"),
        note: t(
            "Insulated outer wall that saves timber: noggings instead of studs behind other walls. The bottom plate runs through doors until the wall stands. The sizes are usual ones and have to be checked.",
            "Gedämmte Außenwand mit wenig Holz: Riegel statt Ständern hinter anstoßenden Wänden. Die Schwelle läuft in Türen durch, bis die Wand steht. Die Querschnitte sind übliche Maße und zu prüfen.",
        ),
        layers: t(
            "panel 18 OSB/3; studs 200 C24 + Mineral wool 035; panel 35 Wood fibre board; counterbattens 40 C24",
            "platte 18 OSB/3; ständer 200 C24 + Mineralwolle 035; platte 35 Holzfaserplatte; konterlattung 40 C24",
        ),
        inner_layers: INNER,
        rules: || {
            let window = OpeningRules {
                lintel_large: 200.0,
                ..OpeningRules::default()
            };
            (
                FramingRules {
                    lintel_large: 200.0,
                    ..FramingRules::default()
                },
                Details {
                    end: Some(EndRules::default()),
                    corner: Some(corner(Backing::Flat, 40.0)),
                    inner_corner: Some(tee(Backing::Noggings, 0.0)),
                    tee: Some(tee(Backing::Noggings, 0.0)),
                    window: Some(window),
                    door: Some(OpeningRules {
                        plate_through: true,
                        ..window
                    }),
                    joint: Some(JointRules::default()),
                    foot: Some(PlateRules::default()),
                    foot_batten: Some(on_floors()),
                    head: Some(PlateRules {
                        pieces: 2,
                        ..PlateRules::default()
                    }),
                    ..Details::default()
                },
            )
        },
        is_lapped: true,
    },
    Shipped {
        id: "fratocad-inner-120",
        name: t("Inner wall 120", "Innenwand 120"),
        note: t(
            "Inner wall with boards on both sides. The sizes are usual ones and have to be checked.",
            "Innenwand, beidseitig beplankt. Die Querschnitte sind übliche Maße und zu prüfen.",
        ),
        layers: INNER,
        inner_layers: INNER,
        rules: || {
            let frame = OpeningRules {
                lintel_on_edge: false,
                lintel_small: 60.0,
                lintel_large: 120.0,
                lintel_pieces: 1,
                ..OpeningRules::default()
            };
            (
                FramingRules {
                    top_plates: 1,
                    lintel_on_edge: false,
                    lintel_large: 120.0,
                    lintel_pieces: 1,
                    ..FramingRules::default()
                },
                Details {
                    end: Some(EndRules::default()),
                    corner: Some(corner(Backing::Upright, 30.0)),
                    inner_corner: Some(tee(Backing::Pair, 30.0)),
                    tee: Some(tee(Backing::Pair, 30.0)),
                    window: Some(frame),
                    door: Some(frame),
                    joint: Some(JointRules::default()),
                    foot: Some(PlateRules::default()),
                    foot_batten: Some(on_floors()),
                    head: Some(PlateRules::default()),
                    ..Details::default()
                },
            )
        },
        is_lapped: false,
    },
];

fn corner(base: Backing, reach: f64) -> CornerRules {
    CornerRules {
        runs: Runs::First,
        base,
        reach,
        ..CornerRules::default()
    }
}

fn tee(base: Backing, reach: f64) -> TeeRules {
    TeeRules {
        base,
        reach,
        ..TeeRules::default()
    }
}

impl Shipped {
    fn group(&self, language: Language) -> Group {
        let (framing, details) = (self.rules)();
        let named = |situation: Situation| Chosen {
            name: situation_name(situation).get(language).to_owned(),
            details: details.only(situation),
        };
        let layers = |text: Text| wall_layers::read(text.get(language)).unwrap_or_default();
        let lapped = self.is_lapped.then(|| Chosen {
            name: LAPPED.get(language).to_owned(),
            details: Details {
                joint: Some(lapped()),
                ..Details::default()
            },
        });
        Group {
            id: self.id.to_owned(),
            name: self.name.get(language).to_owned(),
            state: 0,
            note: self.note.get(language).to_owned(),
            layers: layers(self.layers),
            inner_layers: layers(self.inner_layers),
            framing,
            panels: PanelRules::default(),
            battens: BattenRules::default(),
            details: details.situations().map(named).chain(lapped).collect(),
            built_in: Vec::new(),
        }
    }
}

/// Whether the two are the names that the program itself gives one detail in its two languages. A wall remembers
/// the one it was built with. Whoever looks for a name takes the detail that has exactly that one first: a
/// drawing can have both.
fn is_counterpart(one: &str, other: &str) -> bool {
    let shipped = || {
        Situation::ALL
            .map(situation_name)
            .into_iter()
            .chain([LAPPED])
    };
    let is_one = |text: Text, name: &str| same_name(text.en, name) || same_name(text.de, name);
    shipped().any(|text| is_one(text, one) && is_one(text, other))
}

/// The groups that come with the program, in English and in German.
static GROUPS: LazyLock<[Vec<Group>; 2]> = LazyLock::new(|| {
    [Language::English, Language::German]
        .map(|language| SHIPPED.iter().map(|one| one.group(language)).collect())
});

pub(crate) fn shipped(language: Language) -> &'static [Group] {
    let [english, german] = &*GROUPS;
    match language {
        Language::English => english,
        Language::German => german,
    }
}

pub(crate) fn shipped_by_id(id: &str, language: Language) -> Option<&'static Group> {
    shipped(language).iter().find(|group| group.id == id)
}

/// The shipped group that has this name in one of the languages, in the wanted one.
pub(crate) fn shipped_named(name: &str, language: Language) -> Option<&'static Group> {
    let is_meant = |one: &Shipped| same_name(one.name.en, name) || same_name(one.name.de, name);
    let at = SHIPPED.iter().position(is_meant)?;
    shipped(language).get(at)
}

pub(crate) fn is_shipped(id: &str) -> bool {
    SHIPPED.iter().any(|one| one.id == id)
}
