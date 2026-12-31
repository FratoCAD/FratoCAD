//! A small roof on posts as a construction: carport, terrace roof, porch roof. The recipe says where each timber lies;
//! braces, tenons, birdsmouths and bolts are those that a user would set by hand. See `docs/specs/canopy.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_4, PI};

use frato_command::{Language, Message, number};
use frato_geom::{DVec2, DVec3, Frame};
use frato_timber::brace::{BraceError, BraceOptions, BraceTenon, corners};
use frato_timber::crossing::{Fastened, Through, Unfastened, fasten, places};
use frato_timber::suggest::{TenonOptions, tenon};
use frato_timber::{
    Birdsmouth, Element, ElementId, End, EndCut, Face, FastenerKind, FastenerParts, IssueKind,
    JointId, JointParams, Model, ModelError, Section, TenonDirection, Trim,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::braces::{less_deep, with_way_out};
use crate::canopy_rules::CanopyRules;
use crate::crossings::advice;
use crate::fasteners::usual_diameter;
use crate::handwork::held;
use crate::recipe::{Built, BuiltJoint, BuiltPart, Motion, Numbers};
use crate::roof_plan::is_word;
use crate::specs::t;
use crate::usual::Usual;

/// Most timbers of one canopy.
const MOST: usize = 1_000;
/// Longer and deeper than this is no canopy, in mm.
const LARGEST: f64 = 100_000.0;
/// What at least stays between two posts and below a purlin, in mm.
const ROOM: f64 = 100.0;
/// How steep the rafters may be: 1 to 45 degrees.
pub(crate) const PITCHES: std::ops::RangeInclusive<f64> = PI / 180.0..=FRAC_PI_4;

/// What a canopy stands on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Stand {
    /// Two rows of posts.
    #[default]
    Free,
    /// One row, and a ledger flat against the house.
    Wall,
}

/// How high the front purlin lies above the floor, as it was given.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Height {
    /// Its underside.
    Clear(f64),
    /// Its upper edge.
    Top(f64),
}

/// How the rafters rise, as it was given.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Rise {
    Pitch(f64),
    /// The upper edge of the rafters at the house, above the floor.
    House(f64),
}

/// What holds the rafters on the purlins besides the birdsmouths.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Fixing {
    pub kind: FastenerKind,
    /// The usual one if none is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter: Option<f64>,
}

/// The values of one canopy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct CanopyPlan {
    pub number: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub storey: String,
    /// Of the names that parts get. They are data of the drawing, not of the window.
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub stand: Stand,
    /// The wall whose outer face it was put on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<u32>,
    /// The first corner in plan: of the posts at the front, on a wall that at the face of the wall. It stays when the
    /// depth changes.
    pub start: DVec2,
    /// Along the purlins. The canopy rises to the left of it.
    pub along: DVec2,
    /// The height of the floor.
    #[serde(default)]
    pub base: f64,
    pub length: f64,
    pub depth: f64,
    pub height: Height,
    pub rise: Rise,
    /// Posts in a row; without it they follow from their greatest distance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posts: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixing: Option<Fixing>,
    #[serde(default)]
    pub rules: CanopyRules,
}

/// What follows from the values, in the axes of the canopy: `u` along the purlins, `v` to the back, `z` up from the floor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Laid {
    pub pitch: f64,
    /// The upper edge of the front purlin, and of the back one or the ledger.
    pub tops: (f64, f64),
    /// The front faces of both.
    pub fronts: (f64, f64),
    /// The upper edge of the rafters at the back end.
    pub at_back: f64,
    /// The underside of the rafters at their front end, and where both ends are.
    pub foot: f64,
    pub ends: (f64, f64),
    /// Posts in a row and rafters.
    pub posts: usize,
    pub rafters: usize,
}

/// A row of posts with its purlin, or the ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Front,
    Back,
}

impl Row {
    fn key(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Back => "back",
        }
    }
}

/// The name of one of `count` equal things in a row: the first and the last keep theirs whatever their number.
fn place(index: usize, count: usize) -> String {
    match index {
        0 => "start".to_owned(),
        _ if index + 1 == count => "end".to_owned(),
        _ => (index + 1).to_string(),
    }
}

fn refused(en: impl Into<String>, de: impl Into<String>) -> Message {
    Message::new(en, de)
}

fn both(value: f64, decimals: usize) -> [String; 2] {
    [Language::English, Language::German].map(|language| {
        let text = number(value, decimals, language);
        let short = text.trim_end_matches('0').trim_end_matches(['.', ',']);
        if decimals > 0 { short.to_owned() } else { text }
    })
}

/// A scratch model in which the canopy is put together as somebody would do it by hand, with the key of each part.
#[derive(Default)]
struct Yard {
    model: Model,
    parts: Vec<(String, ElementId)>,
    joints: Vec<(String, JointId)>,
}

impl Yard {
    fn add(&mut self, key: String, element: Element) -> Result<ElementId, Message> {
        let id = self.model.add_element(element);
        let id = id.map_err(|error| Message::from(&error))?;
        self.parts.push((key, id));
        Ok(id)
    }

    fn join(&mut self, key: String, params: JointParams) -> Result<JointId, Message> {
        let id = self.model.add_joint(params);
        let id = id.map_err(|error| Message::from(&error))?;
        self.joints.push((key, id));
        Ok(id)
    }
}

/// What is said of braces that were left out: how many corners, and why.
#[derive(Default)]
struct NoBrace {
    outer: usize,
    /// How far the purlin would have to go on beyond the outer posts.
    needed: f64,
    inner: usize,
    other: Vec<Message>,
}

impl CanopyPlan {
    /// The name the user gave it, or what it is and its number.
    pub fn title(&self, language: Language) -> String {
        if self.name.is_empty() {
            let kind = match self.stand {
                Stand::Free => t("Carport", "Carport"),
                Stand::Wall => t("Terrace roof", "Terrassendach"),
            };
            format!("{} {}", kind.get(language), self.number)
        } else {
            self.name.clone()
        }
    }

    /// The key of a part in the drawing.
    fn key(&self, part: &str) -> String {
        format!("c{}/{part}", self.number)
    }

    /// True if a key such as `c1/post/front/2` is one of this canopy.
    pub fn owns(&self, key: &str) -> bool {
        let unit = key.split_once('/').and_then(|(unit, _)| {
            let number = unit.strip_prefix('c')?;
            number.parse::<u32>().ok()
        });
        unit == Some(self.number)
    }

    /// The way to the back, in plan.
    pub fn inward(&self) -> DVec2 {
        self.along.normalize_or(DVec2::X).perp()
    }

    /// The outer front corner of the first post, in plan.
    pub fn corner(&self) -> DVec2 {
        match self.stand {
            Stand::Free => self.start,
            Stand::Wall => self.start - self.inward() * self.depth,
        }
    }

    /// The middle of each post in plan.
    pub fn post_places(&self) -> Vec<DVec2> {
        let Ok(laid) = self.lay() else {
            return Vec::new();
        };
        let own = &self.rules;
        let (along, inward) = (self.along.normalize_or(DVec2::X), self.inward());
        let field = (self.length - own.post_width) / laid.posts.saturating_sub(1).max(1) as f64;
        let half = own.post_depth / 2.0;
        let rows = match self.stand {
            Stand::Free => vec![half, self.depth - half],
            Stand::Wall => vec![half],
        };
        let in_row = |deep: f64| {
            let first = self.corner() + along * (own.post_width / 2.0) + inward * deep;
            (0..laid.posts).map(move |index| first + along * (field * index as f64))
        };
        rows.into_iter().flat_map(in_row).collect()
    }

    /// Changes what it stands on and leaves it where it is.
    pub fn stand_on(&mut self, stand: Stand) {
        let corner = self.corner();
        if stand == Stand::Free {
            self.wall = None;
            if let (Rise::House(_), Ok(laid)) = (self.rise, self.lay()) {
                self.rise = Rise::Pitch(laid.pitch);
            }
        }
        self.stand = stand;
        self.start = match stand {
            Stand::Free => corner,
            Stand::Wall => corner + self.inward() * self.depth,
        };
    }

    fn frame(&self) -> Result<Frame, Message> {
        let along = self.along.normalize_or_zero();
        let origin = self.corner().extend(self.base);
        Frame::new(origin, along.extend(0.0), along.perp().extend(0.0)).map_err(|_| unfit())
    }

    /// Works out heights, pitch and numbers, or says what does not go together.
    pub fn lay(&self) -> Result<Laid, Message> {
        let own = &self.rules;
        own.check()?;
        let sizes = [self.length, self.depth];
        let is_sane = sizes.iter().all(|size| (0.0..=LARGEST).contains(size));
        let places = [
            self.start.x,
            self.start.y,
            self.along.x,
            self.along.y,
            self.base,
        ];
        if !is_sane || places.iter().any(|value| !value.is_finite()) {
            return Err(unfit());
        }
        let (Height::Clear(given) | Height::Top(given)) = self.height;
        if !(given > 0.0 && given <= LARGEST) {
            return Err(refused(
                "The height of the front purlin must be above the floor.",
                "Die vordere Pfette muss über dem Boden liegen.",
            ));
        }
        let top = match self.height {
            Height::Clear(clear) => clear + own.purlin_height,
            Height::Top(top) => top,
        };
        if top - own.purlin_height - own.gap < ROOM {
            return Err(refused(
                "Under the front purlin there is no room for posts.",
                "Unter der vorderen Pfette ist kein Platz für Pfosten.",
            ));
        }
        let front = (own.post_depth - own.purlin_width) / 2.0;
        let back = match self.stand {
            Stand::Free => self.depth - own.post_depth + front,
            Stand::Wall => self.depth - own.ledger_width,
        };
        let deepest = own.post_depth.max(front + own.purlin_width);
        let needed = match self.stand {
            Stand::Free => own.post_depth + deepest,
            Stand::Wall => own.ledger_width + deepest,
        };
        if self.depth < needed + ROOM {
            let [en, de] = both(needed + ROOM, 0);
            return Err(refused(
                format!("This is not deep enough, it takes at least {en} mm."),
                format!("Das ist nicht tief genug, nötig sind mindestens {de} mm."),
            ));
        }
        let pitch = self.pitch(top, front)?;
        let ends = match self.stand {
            Stand::Free => (
                front - own.overhang_front,
                back + own.purlin_width + own.overhang_back,
            ),
            Stand::Wall => (front - own.overhang_front, self.depth),
        };
        let line = |v: f64| top - own.birdsmouth / pitch.cos() + (v - front) * pitch.tan();
        Ok(Laid {
            pitch,
            tops: (top, top + (back - front) * pitch.tan()),
            fronts: (front, back),
            at_back: line(ends.1) + own.rafter_height / pitch.cos(),
            foot: line(ends.0),
            ends,
            posts: self.posts_in_row()?,
            rafters: self.rafters()?,
        })
    }

    /// The pitch as given, or the one that brings the upper edge of the rafters to the height at the house.
    fn pitch(&self, top: f64, front: f64) -> Result<f64, Message> {
        let own = &self.rules;
        let pitch = match self.rise {
            Rise::Pitch(pitch) => pitch,
            Rise::House(at_house) => {
                // (H - T) cos p = D sin p + s - k
                let (rise, run) = (at_house - top, self.depth - front);
                let radius = rise.hypot(run);
                rise.atan2(run) - ((own.rafter_height - own.birdsmouth) / radius).asin()
            }
        };
        // Half a second of arc for what was typed in degrees.
        let (least, most) = (PITCHES.start() - 1e-6, PITCHES.end() + 1e-6);
        if (least..=most).contains(&pitch) {
            return Ok(pitch);
        }
        let degrees = pitch.to_degrees();
        Err(
            if matches!(self.rise, Rise::House(_)) && degrees.is_finite() {
                let [en, de] = both(degrees, 1);
                refused(
                    format!(
                        "With this height at the house the rafters rise by {en}°; it takes 1 to 45°."
                    ),
                    format!(
                        "Mit dieser Höhe am Haus steigen die Sparren mit {de}°, möglich sind 1 bis 45°."
                    ),
                )
            } else {
                refused(
                    "The pitch must be from 1 to 45 degrees.",
                    "Die Neigung muss zwischen 1 und 45 Grad liegen.",
                )
            },
        )
    }

    /// How many posts stand in a row.
    fn posts_in_row(&self) -> Result<usize, Message> {
        let own = &self.rules;
        let run = self.length - own.post_width;
        let posts = match self.posts {
            Some(posts) => usize::try_from(posts).unwrap_or(usize::MAX).max(2),
            None => (run / own.post_spacing - 1e-9).ceil().max(1.0) as usize + 1,
        };
        let field = run / posts.saturating_sub(1).max(1) as f64;
        if field >= own.post_width + ROOM {
            return Ok(posts);
        }
        Err(refused(
            format!("There is no room for {posts} posts in a row."),
            format!("Für {posts} Pfosten in einer Reihe ist kein Platz."),
        ))
    }

    /// From the middle of the first rafter to that of the last one.
    fn rafter_run(&self) -> f64 {
        let own = &self.rules;
        self.length + 2.0 * (own.overhang - own.edge) - own.rafter_width
    }

    fn rafters(&self) -> Result<usize, Message> {
        let own = &self.rules;
        let run = self.rafter_run();
        if run < own.rafter_width {
            return Err(refused(
                "The purlins are too short for two rafters.",
                "Die Pfetten sind zu kurz für zwei Sparren.",
            ));
        }
        let fields = (run / own.spacing - 1e-9).ceil().max(1.0);
        if run / fields < own.rafter_width {
            return Err(refused(
                "The rafters would touch each other.",
                "Die Sparren würden aneinanderstoßen.",
            ));
        }
        Ok(fields as usize + 1)
    }

    /// The length of the purlins and of the rafters before they are cut.
    pub fn lengths(&self) -> Result<[f64; 2], Message> {
        let laid = self.lay()?;
        Ok([
            self.length + 2.0 * self.rules.overhang,
            self.rafter_length(&laid),
        ])
    }

    fn rafter_length(&self, laid: &Laid) -> f64 {
        let (sin, cos) = laid.pitch.sin_cos();
        (laid.ends.1 - laid.ends.0 + self.rules.rafter_height * sin) / cos
    }

    pub fn build(&self) -> Result<Built, Message> {
        if !is_word(&self.name) {
            return Err(unfit());
        }
        let laid = self.lay()?;
        let frame = self.frame()?;
        if laid.posts * 4 + laid.rafters > MOST {
            return Err(refused(
                format!("This would be more than {MOST} timbers."),
                format!("Das wären mehr als {MOST} Hölzer."),
            ));
        }
        let rows: &[Row] = match self.stand {
            Stand::Free => &[Row::Front, Row::Back],
            Stand::Wall => &[Row::Front],
        };
        let mut yard = Yard::default();
        let mut notes = Vec::new();
        let mut rails = Vec::new();
        for row in rows {
            let (rail, posts) = self.row(&mut yard, &frame, &laid, *row)?;
            rails.push((*row, rail, posts));
        }
        let mut carriers: Vec<(&str, ElementId)> = rails
            .iter()
            .map(|(row, rail, _)| (row.key(), *rail))
            .collect();
        if self.stand == Stand::Wall {
            carriers.push(("house", self.ledger(&mut yard, &frame, &laid)?));
        }
        self.brace(&mut yard, &rails, &mut notes)?;
        let rafters = self.lay_rafters(&mut yard, &frame, &laid, &carriers)?;
        if let Some(fixing) = self.fixing {
            self.fix(&mut yard, fixing, &carriers, &rafters, &mut notes)?;
        }
        self.finish(&yard, notes)
    }

    fn beam(
        &self,
        frame: &Frame,
        (origin, x, y): (DVec3, DVec3, DVec3),
        (width, height): (f64, f64),
        length: f64,
        [name, subgroup]: [[&'static str; 2]; 2],
    ) -> Result<Element, Message> {
        let axes = Frame::new(
            frame.point_to_world(origin),
            frame.vector_to_world(x),
            frame.vector_to_world(y),
        );
        let axes = axes.map_err(|_| unfit())?;
        let element = Element::beam(axes, Section::Rect { width, height }, length);
        let mut element = element.map_err(|error| Message::from(&error))?;
        let say = |[en, de]: [&'static str; 2]| t(en, de).get(self.language).to_owned();
        let attributes = &mut element.attributes;
        attributes.name = say(name);
        attributes.group = self.title(self.language);
        attributes.subgroup = say(subgroup);
        attributes.material.clone_from(&self.rules.material);
        Ok(element)
    }

    /// One row: the purlin and its posts from the first to the last.
    fn row(
        &self,
        yard: &mut Yard,
        frame: &Frame,
        laid: &Laid,
        row: Row,
    ) -> Result<(ElementId, Vec<ElementId>), Message> {
        let own = &self.rules;
        let ((top, front), post) = match row {
            Row::Front => ((laid.tops.0, laid.fronts.0), 0.0),
            Row::Back => ((laid.tops.1, laid.fronts.1), self.depth - own.post_depth),
        };
        let under = top - own.purlin_height;
        let purlin = self.beam(
            frame,
            (DVec3::new(-own.overhang, front, under), DVec3::X, DVec3::Y),
            (own.purlin_width, own.purlin_height),
            self.length + 2.0 * own.overhang,
            [["Purlin", "Pfette"], ["Purlins", "Pfetten"]],
        )?;
        let rail = yard.add(self.key(&format!("purlin/{}", row.key())), purlin)?;
        let field = (self.length - own.post_width) / laid.posts.saturating_sub(1).max(1) as f64;
        let mut posts = Vec::with_capacity(laid.posts);
        for index in 0..laid.posts {
            let timber = self.beam(
                frame,
                (
                    DVec3::new(field * index as f64, post, own.gap),
                    DVec3::Z,
                    DVec3::X,
                ),
                (own.post_width, own.post_depth),
                under - own.gap,
                [["Post", "Pfosten"], ["Posts", "Pfosten"]],
            )?;
            let key = format!("post/{}/{}", row.key(), place(index, laid.posts));
            posts.push(yard.add(self.key(&key), timber)?);
        }
        Ok((rail, posts))
    }

    fn ledger(&self, yard: &mut Yard, frame: &Frame, laid: &Laid) -> Result<ElementId, Message> {
        let own = &self.rules;
        let under = laid.tops.1 - own.ledger_height;
        if under < 0.0 {
            return Err(refused(
                "The ledger would reach below the floor.",
                "Der Streichbalken läge unter dem Boden.",
            ));
        }
        let origin = DVec3::new(-own.overhang, laid.fronts.1, under);
        let ledger = self.beam(
            frame,
            (origin, DVec3::X, DVec3::Y),
            (own.ledger_width, own.ledger_height),
            self.length + 2.0 * own.overhang,
            [["Ledger", "Streichbalken"], ["Purlins", "Pfetten"]],
        )?;
        yard.add(self.key("ledger"), ledger)
    }

    /// Braces on both sides of each post where there is room, and the tenons of the posts.
    fn brace(
        &self,
        yard: &mut Yard,
        rails: &[(Row, ElementId, Vec<ElementId>)],
        notes: &mut Vec<Message>,
    ) -> Result<(), Message> {
        let own = &self.rules;
        let has_tenon = own.tenon > 0.0;
        let options = BraceOptions {
            leg: own.leg,
            angle: FRAC_PI_4,
            to_axis: false,
            section: (own.brace_width, own.brace_height),
            tenon: has_tenon.then_some(BraceTenon {
                length: own.of_braces(),
                thickness: own.tenon_thickness,
                play: 0.0,
                direction: own.tenon_direction,
            }),
        };
        let mut left_out = NoBrace::default();
        // The shortest one, and how long it was to be.
        let mut shorter: Option<(f64, f64)> = None;
        let mut meets = false;
        for (row, rail, posts) in rails {
            let field =
                (self.length - own.post_width) / posts.len().saturating_sub(1).max(1) as f64;
            let clear = field - own.post_width;
            let mut fresh = BTreeSet::new();
            let bays = if own.leg > 0.0 { posts.as_slice() } else { &[] };
            for (index, post) in bays.iter().enumerate() {
                let found = corners(&yard.model, *post, *rail);
                let found = found.map_err(|issue| Message::from(&issue))?;
                let of_post = place(index, posts.len());
                for (is_right, corner) in [(false, 0), (true, 1)] {
                    let is_outer = index + usize::from(is_right) == 0
                        || (is_right && index + 1 == posts.len());
                    if !is_outer && own.leg > clear / 2.0 + 1e-6 {
                        left_out.inner += 1;
                        continue;
                    }
                    // Along the purlin the corner to the right comes first.
                    let Some(corner) = found.get(1 - corner) else {
                        continue;
                    };
                    let brace = yard
                        .model
                        .fit_brace(corner, &options)
                        .and_then(|mut brace| {
                            let attributes = &mut brace.element.attributes;
                            attributes.name = t("Brace", "Kopfband").get(self.language).to_owned();
                            attributes.group = self.title(self.language);
                            attributes.subgroup =
                                t("Braces", "Kopfbänder").get(self.language).to_owned();
                            attributes.material.clone_from(&own.material);
                            yard.model.add_brace(brace).map_err(BraceError::Other)
                        });
                    let (id, joints) = match brace {
                        Ok(made) => made,
                        Err(BraceError::NoRoom { timber, needed, .. })
                            if is_outer && timber == *rail =>
                        {
                            left_out.outer += 1;
                            left_out.needed = needed;
                            continue;
                        }
                        Err(error) => {
                            left_out.other.push(why(&error));
                            continue;
                        }
                    };
                    let side = if is_right { "right" } else { "left" };
                    let key = self.key(&format!("brace/{}/{of_post}/{side}", row.key()));
                    for (joint, end) in joints.into_iter().zip(["foot", "head"]) {
                        yard.joints.push((format!("{key}/{end}"), joint));
                        fresh.insert(joint);
                    }
                    yard.parts.push((key, id));
                }
            }
            let note = less_deep(&yard.model, &fresh, own.of_braces());
            notes.extend(note.filter(|note| !notes.contains(note)));
            // As `joint.brace` does: first the braces, then what meets in one timber gets shorter.
            for host in posts.iter().chain([rail]) {
                let done = yard.model.part_tenons(*host, &fresh);
                if let Some(done) = done.map_err(|error| Message::from(&error))? {
                    shorter = shortest(shorter, (done.length, own.of_braces()));
                    meets |= !done.is_apart;
                }
            }
            let mut heads = BTreeSet::new();
            for (index, post) in posts.iter().enumerate() {
                let options = TenonOptions {
                    thickness: own.tenon_thickness,
                    length: Some(own.tenon),
                    direction: Some(TenonDirection::Axis),
                    ..TenonOptions::default()
                };
                let params = if has_tenon {
                    tenon(&yard.model, *post, *rail, options).map_err(|issue| of_tenon(&issue))?
                } else {
                    JointParams::Trim(Trim {
                        guest: *post,
                        guest_end: End::End,
                        host: *rail,
                        host_face: Face::ZMin,
                    })
                };
                let of_post = place(index, posts.len());
                let key = self.key(&format!("post/{}/{of_post}/head", row.key()));
                heads.insert(yard.join(key, params)?);
            }
            let done = yard.model.part_tenons(*rail, &heads);
            if let Some(done) = done.map_err(|error| Message::from(&error))? {
                shorter = shortest(shorter, (done.length, own.tenon));
                meets |= !done.is_apart;
            }
        }
        let clear = (self.length - own.post_width)
            / rails.first().map_or(1.0, |(_, _, posts)| {
                posts.len().saturating_sub(1).max(1) as f64
            })
            - own.post_width;
        left_out.say(own, clear, notes);
        if let Some((length, wanted)) = shorter.filter(|_| !meets) {
            let ([en, de], [was, war]) = (both(length, 1), both(wanted, 1));
            notes.push(Message::new(
                format!("Where two braces meet in a post, their tenons are {en} mm long and not {was}, so that they do not run into each other."),
                format!("Wo sich zwei Kopfbänder in einem Pfosten treffen, sind ihre Zapfen {de} mm lang statt {war}, damit sie sich nicht treffen."),
            ));
        }
        if meets {
            notes.push(Message::new(
                "In the posts the tenons of the braces still run into each other, however short. Take thicker posts, or leave the tenons out with `tenon=0`.",
                "In den Pfosten treffen sich die Zapfen der Kopfbänder auch gekürzt noch. Nimm dickere Pfosten, oder lass die Zapfen mit „zapfenlänge=0“ weg.",
            ));
        }
        Ok(())
    }

    fn lay_rafters(
        &self,
        yard: &mut Yard,
        frame: &Frame,
        laid: &Laid,
        carriers: &[(&str, ElementId)],
    ) -> Result<Vec<(String, ElementId)>, Message> {
        let own = &self.rules;
        let (sin, cos) = laid.pitch.sin_cos();
        let first = own.edge - own.overhang;
        let field = self.rafter_run() / laid.rafters.saturating_sub(1).max(1) as f64;
        let mut rafters = Vec::with_capacity(laid.rafters);
        for index in 0..laid.rafters {
            // Its Y looks back along the purlins, so that its Z looks up.
            let side = first + own.rafter_width + field * index as f64;
            let timber = self.beam(
                frame,
                (
                    DVec3::new(side, laid.ends.0, laid.foot),
                    DVec3::new(0.0, cos, sin),
                    DVec3::NEG_X,
                ),
                (own.rafter_width, own.rafter_height),
                self.rafter_length(laid),
                [["Rafter", "Sparren"], ["Rafters", "Sparren"]],
            )?;
            let name = place(index, laid.rafters);
            let key = self.key(&format!("rafter/{name}"));
            let id = yard.add(key.clone(), timber)?;
            for (carrier, purlin) in carriers {
                let seat = JointParams::Birdsmouth(Birdsmouth {
                    rafter: id,
                    purlin: *purlin,
                    seat: Face::ZMax,
                    heel: Face::YMin,
                    max_depth: None,
                });
                yard.join(format!("{key}/seat/{carrier}"), seat)?;
            }
            for (end, step) in [(End::Start, "foot"), (End::End, "head")] {
                let cut = JointParams::EndCut(EndCut {
                    element: id,
                    end,
                    mitre: 0.0,
                    plumb: laid.pitch,
                    inset: 0.0,
                });
                yard.join(format!("{key}/{step}"), cut)?;
            }
            rafters.push((name, id));
        }
        Ok(rafters)
    }

    /// A bolt or a screw through every crossing that has room for it.
    fn fix(
        &self,
        yard: &mut Yard,
        fixing: Fixing,
        carriers: &[(&str, ElementId)],
        rafters: &[(String, ElementId)],
        notes: &mut Vec<Message>,
    ) -> Result<(), Message> {
        let diameter = fixing.diameter.unwrap_or(usual_diameter(fixing.kind));
        let mut parts = FastenerParts::new(fixing.kind, diameter);
        let mut found = Vec::new();
        for (carrier, purlin) in carriers {
            for (name, rafter) in rafters {
                let pair = [*purlin, *rafter];
                let place = places(&yard.model, &pair, Through::Square, 1).unwrap_or_default();
                let key = self.key(&format!("rafter/{name}/bolt/{carrier}"));
                found.extend(place.into_iter().map(|place| (key.clone(), place)));
            }
        }
        // How deep the washer has to go to lie flat on a slope says the first crossing that has room for one.
        let trial = found.iter().find_map(|(_, place)| {
            let one = fasten(&yard.model, std::slice::from_ref(place), &parts);
            one.into_iter().flatten().next()
        });
        let sloping = trial.iter().flat_map(|one| &one.advice);
        let needed = sloping.filter_map(|advice| match advice {
            IssueKind::FastenerNotFlat { needed } => Some(needed.ceil()),
            _ => None,
        });
        parts.head.depth = needed.fold(0.0, f64::max);
        let (keys, all): (Vec<String>, Vec<_>) = found.into_iter().unzip();
        let mut set: Vec<Fastened> = Vec::new();
        let mut blocked: BTreeMap<String, usize> = BTreeMap::new();
        let mut unfit: Vec<Message> = Vec::new();
        for (key, one) in keys.into_iter().zip(fasten(&yard.model, &all, &parts)) {
            match one {
                Ok(one) => {
                    let params = JointParams::Fastener(Box::new(one.fastener.clone()));
                    yard.join(key, params)?;
                    set.push(one);
                }
                Err(Unfastened::NoSpace { timber, .. }) => {
                    let element = yard.model.element(timber);
                    let name = element.map(|own| own.attributes.name.clone());
                    *blocked.entry(name.unwrap_or_default()).or_default() += 1;
                }
                Err(Unfastened::Other(ModelError::Unfit(kind))) => unfit.push(Message::from(&kind)),
                Err(Unfastened::Other(error)) => unfit.push(Message::from(&error)),
                Err(Unfastened::Fastened | Unfastened::TooShort { .. } | Unfastened::NoWood(_)) => {
                }
            }
        }
        for (name, count) in blocked {
            notes.push(Message::new(
                format!("{count} crossings got no bolt, because there is no room for the nut: {name} is there. Screws need no nut."),
                format!("{count} Kreuzungen bleiben ohne Bolzen, weil für die Mutter kein Platz ist: Dort sitzt {name}. Holzschrauben brauchen keine Mutter."),
            ));
        }
        if let Some(why) = unfit.first() {
            let count = unfit.len();
            notes.push(Message::new(
                format!("{count} crossings got no bolt or screw: {}", why.en),
                format!(
                    "{count} Kreuzungen bleiben ohne Bolzen oder Schraube: {}",
                    why.de
                ),
            ));
        }
        notes.extend(advice(&set));
        Ok(())
    }

    /// Reads the parts and joints out of the scratch model. Every part has an anchor of its own, as they do not go the same
    /// way when a value changes: a post goes with its place in the row, a rafter with the pitch, a brace with its post.
    fn finish(&self, yard: &Yard, notes: Vec<Message>) -> Result<Built, Message> {
        let mut built = Built {
            said_once: notes,
            ..Built::default()
        };
        let mut at: BTreeMap<ElementId, ElementId> = BTreeMap::new();
        for (index, (key, id)) in yard.parts.iter().enumerate() {
            let element = yard.model.element(*id).ok_or_else(unfit)?.clone();
            at.insert(*id, ElementId(index as u64));
            // The ledger lies flat against the house, whatever its section.
            let is_ledger = *key == self.key("ledger");
            let hold = DVec2::new(if is_ledger { 1.0 } else { 0.5 }, 0.5);
            let anchor = held(&element.frame, &element.kind, hold);
            built.parts.push(BuiltPart {
                key: key.clone(),
                anchor: anchor.map_err(|_| unfit())?,
                hold,
                element,
                run: None,
            });
        }
        let place = |id: ElementId| at.get(&id).copied().unwrap_or(id);
        for (key, id) in &yard.joints {
            let joint = yard.model.joint(*id).ok_or_else(unfit)?;
            built.joints.push(BuiltJoint {
                key: key.clone(),
                params: joint.params.remapped(&place),
            });
        }
        Ok(built)
    }

    pub fn renumbered(&self, numbers: &Numbers) -> Self {
        let number = numbers.get(&("canopy", self.number)).copied();
        let wall = self.wall.map(|wall| {
            let copy = numbers.get(&("wall", wall)).copied();
            copy.unwrap_or(wall)
        });
        Self {
            number: number.unwrap_or(self.number),
            wall,
            ..self.clone()
        }
    }

    pub fn moved(&self, motion: &Motion) -> Option<Self> {
        let origin = motion.in_plan(DVec2::ZERO)?;
        Some(Self {
            start: motion.in_plan(self.start)?,
            along: motion.in_plan(self.along)? - origin,
            base: self.base + motion.up(),
            ..self.clone()
        })
    }

    /// What a carpenter wants to know of it: how high, how steep, how many.
    pub fn measures(&self) -> Result<Map<String, Value>, Message> {
        let laid = self.lay()?;
        let [purlin, rafter] = self.lengths()?;
        let clear = laid.tops.0 - self.rules.purlin_height;
        let posts = match self.stand {
            Stand::Free => laid.posts * 2,
            Stand::Wall => laid.posts,
        };
        let mut out = Map::new();
        for (name, value) in [
            ("height", json!(clear)),
            ("top", json!(laid.tops.0)),
            ("pitch", json!(laid.pitch)),
            ("at_house", json!(laid.at_back)),
            ("posts", json!(laid.posts)),
            ("all_posts", json!(posts)),
            ("rafters", json!(laid.rafters)),
            ("purlin_length", json!(purlin)),
            ("rafter_length", json!(rafter)),
        ] {
            out.insert(name.into(), value);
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
        object.insert("language".into(), json!(t("en", "de").get(self.language)));
        // One of the drawing was worked out before.
        object.extend(self.measures().unwrap_or_default());
        view
    }
}

impl NoBrace {
    fn say(&self, own: &CanopyRules, clear: f64, notes: &mut Vec<Message>) {
        let [leg, schenkel] = both(own.leg, 1);
        if self.outer > 0 {
            let ([en, de], [least, mindestens]) =
                (both(own.overhang, 1), both(self.needed.ceil(), 0));
            notes.push(Message::new(
                format!("There are no braces at the outer corners: the purlin goes on for {en} mm there, and braces with a leg of {leg} mm need {least} mm."),
                format!("An den äußeren Ecken gibt es keine Kopfbänder: Die Pfette ragt dort {de} mm über, Kopfbänder mit {schenkel} mm Schenkel brauchen {mindestens} mm."),
            ));
        }
        if self.inner > 0 {
            let most = (clear / 2.0).floor();
            let ([en, de], [at_most, bis]) = (both(clear, 1), both(most, 0));
            notes.push(Message::new(
                format!("There are no braces between the posts: with {en} mm between them two braces fit up to a leg of {at_most} mm."),
                format!("Zwischen den Pfosten gibt es keine Kopfbänder: Bei {de} mm Abstand passen zwei nur bis {bis} mm Schenkel."),
            ));
        }
        if let Some(first) = self.other.first() {
            let count = self.other.len();
            notes.push(Message::new(
                format!("{count} braces were left out: {}", first.en),
                format!("{count} Kopfbänder fehlen: {}", first.de),
            ));
        }
    }
}

fn shortest(known: Option<(f64, f64)>, found: (f64, f64)) -> Option<(f64, f64)> {
    let known = known.filter(|known| known.0 <= found.0);
    Some(known.unwrap_or(found))
}

/// Why a brace does not go into its corner, without the number of a timber: it has none yet.
fn why(error: &BraceError) -> Message {
    match error {
        BraceError::LegTooShort { least } => {
            let [en, de] = both(least.ceil(), 0);
            Message::new(
                format!("for this section the leg has to be at least {en} mm."),
                format!("Für diesen Querschnitt muss der Schenkel mindestens {de} mm lang sein."),
            )
        }
        BraceError::NoRoom { there, .. } => {
            let [en, de] = both(there.floor(), 0);
            Message::new(
                format!("there are only {en} mm from the corner to the end of the timber."),
                format!("Vom Eck bis zum Ende des Holzes sind es nur {de} mm."),
            )
        }
        BraceError::TooFlat | BraceError::InAir { .. } => Message::new(
            "they would not lie on the post or the purlin with their whole end.",
            "Sie lägen nicht mit dem ganzen Ende an Pfosten oder Pfette an.",
        ),
        BraceError::Other(issue) => with_way_out(issue),
    }
}

fn of_tenon(issue: &IssueKind) -> Message {
    let why = Message::from(issue);
    Message::new(
        format!(
            "The tenons of the posts do not go into the purlins: {}",
            why.en
        ),
        format!(
            "Die Zapfen der Pfosten passen nicht in die Pfetten: {}",
            why.de
        ),
    )
}

fn unfit() -> Message {
    refused(
        "The values of the canopy do not fit together.",
        "Die Werte des Vordachs passen nicht zusammen.",
    )
}
