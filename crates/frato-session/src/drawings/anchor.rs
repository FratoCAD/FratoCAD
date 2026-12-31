//! What a point on a plan hangs on: a place of a part, a hole of a part, two edges that cross, or on a ground plan a wall
//! ([`OnWall`]), and seen from the side an opening, a wall, a floor or a roof ([`OnSide`]). It is found anew whenever the plan is drawn, and never looks for something else near by.

mod cut;
pub(crate) use cut::Cut;
use std::collections::BTreeMap;
use std::sync::OnceLock;

use frato_command::Message;
use frato_drawing::{MadeBy, OwnWay, PlanInput, Round};
use frato_geom::DVec3;
use frato_timber::{ElementId, Model};
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use super::kept::Kept;
use super::on_side::{self, OnSide, Sides, Sight};
use super::on_wall::{Lost, OnWall, Walls};
use crate::doc::Doc;
use crate::engine::Engine;
use crate::named::Named;
use crate::sheets::kept::Equals;
use crate::sheets::maker_of;
use crate::tied::{Mirrored, Place};

/// One point.
pub(crate) type Anchor = Kept<On>;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub(crate) enum On {
    Cut {
        cut: Box<Cut>,
    },
    Hole {
        hole: Hole,
    },
    /// Two places on each of two edges. The point is where these cross in the view, on the first one.
    Crossing {
        crossing: Box<[[Kept<Place>; 2]; 2]>,
    },
    Wall {
        wall: OnWall,
    },
    /// On an elevation or an upright section.
    Side {
        side: Box<OnSide>,
    },
    Part(Place),
    /// Something that only a newer version knows.
    Newer(Map<String, Value>),
}

/// The forms that are told apart by what can be read. A [`On::Side`] is known by its name.
#[derive(Deserialize)]
#[serde(untagged)]
enum Plain {
    Hole {
        hole: Hole,
    },
    Crossing {
        crossing: Box<[[Kept<Place>; 2]; 2]>,
    },
    Wall {
        wall: OnWall,
    },
    Part(Place),
    Newer(Map<String, Value>),
}

impl<'de> Deserialize<'de> for On {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(from)?;
        if let Value::Object(own) = &value
            && let Some(data) = own.get("cut")
        {
            if own.len() == 1
                && let Some(cut) = Cut::read(data)
            {
                return Ok(Self::Cut { cut: Box::new(cut) });
            }
            return Ok(Self::Newer(own.clone()));
        }
        if let Value::Object(own) = &value
            && let Some(side) = own.get("side")
        {
            // No other form is taken in its place.
            let side = on_side::read(side).map(Box::new);
            return Ok(side.map_or_else(|| Self::Newer(own.clone()), |side| Self::Side { side }));
        }
        let own = Plain::deserialize(value).map_err(D::Error::custom)?;
        Ok(match own {
            Plain::Hole { hole } => Self::Hole { hole },
            Plain::Crossing { crossing } => Self::Crossing { crossing },
            Plain::Wall { wall } => Self::Wall { wall },
            Plain::Part(place) => Self::Part(place),
            Plain::Newer(own) => Self::Newer(own),
        })
    }
}

/// A hole, or something else that is round.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Hole {
    element: u64,
    /// The joint that made it. None if the timber itself is round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    joint: Option<u64>,
    /// The timber it is made for, if the joint makes the same for each of several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    partner: Option<u64>,
    /// Which one it is of those that the joint makes in this part, also when others are left out. A hole of a joint
    /// without it is none that could be found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    role: Option<u32>,
    /// The way from the middle to a point of the edge, in the frame of the part. None for the middle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rim: Option<[f64; 3]>,
}

/// Why a point is not there now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Away {
    /// A named corner is gone or no longer seen.
    Cut { element: u64, joint: u64 },
    /// Its part is gone.
    Part,
    /// The part is there, but its hole or its edge is not.
    Piece,
    /// It is there, but not to be seen in this view.
    Unseen,
    /// Its wall, its floor or its roof is gone, or what of it the point hangs on.
    Wall(Lost),
    /// Nobody says here where north is.
    North,
    /// Only a newer version knows what it hangs on.
    Newer,
}

/// What is known of the model beside the plan itself: what made each of the features of a part, and the walls of a
/// ground plan or what of the house is seen from the side.
#[derive(Debug, Default)]
pub(super) struct Origins {
    corners: BTreeMap<u64, Corners>,
    makers: BTreeMap<u64, Vec<MadeBy>>,
    pub walls: Option<Walls>,
    /// What gives heights where a plan shows the house from the side.
    pub sides: Option<Sides>,
    /// On the sheet of a part, for which parts it is.
    pub equals: Option<Equals>,
}

#[derive(Debug)]
struct Corners {
    // The part sheet may begin at a cut-back end instead of the original
    // blank. Such an end is not a blank side for a second cut to lean on.
    ends: [f64; 2],
    found: OnceLock<Vec<(Cut, DVec3)>>,
}

/// The joints behind the features of the parts of a plan.
pub(super) fn origins(input: &PlanInput, engine: &Engine) -> Origins {
    let parts = input.parts.iter().filter(|part| !part.features.is_empty());
    let mut corners = BTreeMap::new();
    let all = parts.filter_map(|part| {
        let planned = &engine.plan()?.part(ElementId(part.id))?.part;
        let cuts = &planned.cuts;
        let start = -planned.extension.0;
        corners.insert(
            part.id,
            Corners {
                ends: [start, start + planned.gross_length()],
                found: OnceLock::new(),
            },
        );
        let own: Vec<MadeBy> = cuts.iter().map(maker_of).collect();
        // They stand in the same order.
        (own.len() == part.features.len()).then_some((part.id, own))
    });
    let makers = all.collect();
    Origins {
        corners,
        makers,
        walls: None,
        sides: None,
        equals: None,
    }
}

/// What the points of a view are looked for in.
#[derive(Clone, Copy)]
pub(super) struct Scene<'a> {
    pub model: &'a Model,
    pub plan: &'a frato_drawing::SeenPlan,
    pub origins: &'a Origins,
    /// The key of the view.
    pub view: &'a str,
}

impl Scene<'_> {
    /// How somebody looks at the house in this view. None from above or aslant.
    fn sight(&self) -> Option<Sight> {
        let mut planes = self.plan.planes().into_iter();
        let (_, right, up) = planes.find(|(key, ..)| key == self.view)?;
        Sight::of((right, up), self.plan.input(), self.view)
    }
}

impl From<Place> for Anchor {
    fn from(place: Place) -> Self {
        On::Part(place).into()
    }
}

impl Hole {
    /// The one that is seen there, if it can be found again. `rim` is a point on its edge.
    pub(super) fn of(round: &Round, rim: Option<DVec3>, scene: Scene<'_>) -> Option<Self> {
        let element = scene.model.element(ElementId(round.part))?;
        let made_by = match round.feature {
            Some(at) => Some(*scene.origins.makers.get(&round.part)?.get(at)?),
            None => None,
        };
        let rim = rim.and_then(|rim| (rim - round.middle).try_normalize());
        Some(Self {
            element: round.part,
            joint: made_by.map(|own| own.joint),
            partner: made_by.and_then(|own| own.partner),
            role: made_by.map(|own| own.role),
            rim: rim.map(|way| element.frame.vector_to_local(way).to_array()),
        })
    }

    fn index<'a>(
        &self,
        mut makers: impl Iterator<Item = &'a MadeBy>,
    ) -> Result<Option<usize>, Away> {
        Ok(match self.joint {
            None => None,
            Some(joint) => {
                let made_by = self.role.map(|role| MadeBy {
                    joint,
                    partner: self.partner,
                    role,
                });
                let at = makers.position(|own| Some(*own) == made_by);
                Some(at.ok_or(Away::Piece)?)
            }
        })
    }

    pub(super) fn circle(
        &self,
        part: &frato_drawing::PlanPart,
        toward: Option<DVec3>,
    ) -> Option<Round> {
        let feature = self.index(part.made_by.iter().flatten()).ok()?;
        part.circle(feature, toward)
    }

    pub(super) fn point(&self, round: Round, model: &Model) -> Result<DVec3, Away> {
        let Some(rim) = self.rim else {
            return Ok(round.middle);
        };
        let element = model.element(ElementId(self.element)).ok_or(Away::Part)?;
        let way = element.frame.vector_to_world(DVec3::from_array(rim));
        Ok(round.middle + way * (round.diameter / 2.0))
    }

    /// It with its middle and its diameter, where it is seen now.
    pub(super) fn now(&self, scene: Scene<'_>) -> Result<Round, Away> {
        if scene.model.element(ElementId(self.element)).is_none() {
            return Err(Away::Part);
        }
        let own = scene.origins.makers.get(&self.element);
        let feature = self.index(own.into_iter().flatten())?;
        let mut rounds = scene.plan.rounds(scene.view).iter();
        let own = rounds.find(|own| own.part == self.element && own.feature == feature);
        own.copied().ok_or(Away::Unseen)
    }
}

impl On {
    /// Where it is in the world.
    pub(super) fn now(&self, scene: Scene<'_>) -> Result<DVec3, Away> {
        let on_part = |place: &Place| place.now(scene.model).ok_or(Away::Part);
        match self {
            Self::Cut { cut } => cut.now(scene),
            Self::Part(place) => on_part(place),
            Self::Hole { hole } => hole.point(hole.now(scene)?, scene.model),
            Self::Crossing { crossing } => {
                let [[a, b], [c, d]] = crossing.as_ref();
                let edges = [[on_part(a)?, on_part(b)?], [on_part(c)?, on_part(d)?]];
                if !edges
                    .iter()
                    .all(|edge| scene.plan.is_edge_seen(scene.view, *edge))
                {
                    return Err(Away::Unseen);
                }
                let at = scene.plan.crossing(scene.view, edges);
                at.ok_or(Away::Piece)
            }
            Self::Wall { wall } => {
                let walls = scene.origins.walls.as_ref().ok_or(Away::Unseen)?;
                wall.now(walls).map_err(Away::Wall)
            }
            Self::Side { side } => {
                let sides = scene.origins.sides.as_ref().ok_or(Away::Unseen)?;
                let sight = scene.sight().ok_or(Away::Unseen)?;
                side.now(sides, Some(&sight)).map_err(Away::Wall)
            }
            Self::Newer(_) => Err(Away::Newer),
        }
    }

    /// Lets it stay where it is on a part that is a mirror image now.
    pub fn mirror(&mut self, by: &Mirrored<'_>) {
        match self {
            Self::Part(place) => place.mirror(by),
            Self::Hole { hole } => {
                let parts = by.part(ElementId(hole.element));
                if let (Some(rim), Some([old, new])) = (&mut hole.rim, parts) {
                    let way = old.frame.vector_to_world(DVec3::from_array(*rim));
                    *rim = new.frame.vector_to_local(by.way(way)).to_array();
                }
            }
            Self::Crossing { crossing } => {
                let places = crossing.iter_mut().flatten();
                places.for_each(|place| place.mirror(by));
            }
            // Along a wall it goes from the ends of that, which were mirrored themselves.
            // The cut planes are mapped together after the whole model change.
            Self::Cut { .. } | Self::Wall { .. } | Self::Side { .. } | Self::Newer(_) => {}
        }
    }

    /// Lets it hang at the same place of a part that is equal to its own. A hole there is made by another joint, and it
    /// is found only if both parts share that one.
    pub fn hand_over(&mut self, from: u64, to: u64) {
        match self {
            Self::Part(place) => place.hand_over(from, to),
            Self::Hole { hole } if hole.element == from => hole.element = to,
            Self::Crossing { crossing } => {
                let places = crossing.iter_mut().flatten();
                places.for_each(|place| place.hand_over(from, to));
            }
            Self::Cut { .. }
            | Self::Hole { .. }
            | Self::Wall { .. }
            | Self::Side { .. }
            | Self::Newer(_) => {}
        }
    }

    /// Whether it lies only beside a wall, and that is gone.
    pub fn is_beside_nothing(&self, doc: &Doc) -> bool {
        matches!(self, Self::Side { side } if side.is_loose(doc))
    }

    /// See [`OnSide::let_go`].
    pub fn let_go(&mut self, before: &Doc, doc: &Doc) {
        if let Self::Side { side } = self {
            side.let_go(before, doc);
        }
    }

    /// On what it hangs, in the words of an answer. What counts of a wall or a floor depends on the way that is measured.
    pub(super) fn said(&self, way: OwnWay, scene: Scene<'_>) -> Message {
        let called = |id: ElementId| scene.model.called(id);
        let nothing = || Message::new("nothing", "nichts");
        let origins = scene.origins;
        match self {
            Self::Cut { cut } => cut.said(scene.model),
            Self::Side { side } => {
                let Some(sides) = &origins.sides else {
                    return nothing();
                };
                let (up, along) = (side.said_up(sides), side.said_along(sides));
                match way {
                    OwnWay::Upright => up,
                    OwnWay::Level => along,
                    OwnWay::Straight | OwnWay::Square => Message::new(
                        format!("{} ({})", up.en, along.en),
                        format!("{} ({})", up.de, along.de),
                    ),
                }
            }
            Self::Wall { wall } => {
                let walls = origins.walls.as_ref();
                walls.map_or_else(nothing, |walls| wall.said(walls))
            }
            Self::Hole { hole } => {
                let of = called(ElementId(hole.element));
                Message::new(format!("hole in {of}"), format!("Bohrung in {of}"))
            }
            Self::Crossing { .. } => {
                let mut parts = self.parts();
                parts.dedup();
                let of = parts
                    .into_iter()
                    .map(called)
                    .collect::<Vec<_>>()
                    .join(" / ");
                Message::new(of.clone(), of)
            }
            Self::Part(place) => match place.part() {
                Some(part) => Message::new(called(part), called(part)),
                None => nothing(),
            },
            Self::Newer(_) => Message::new("something newer", "etwas aus einer neueren Version"),
        }
    }

    /// Whether a dimension goes on without it when its part is gone. The others let it sleep.
    pub fn is_plain(&self) -> bool {
        matches!(self, Self::Part(_))
    }

    /// Whether it hangs on nothing.
    pub fn is_free(&self) -> bool {
        matches!(self, Self::Part(place) if place.part().is_none())
    }

    pub fn parts(&self) -> Vec<ElementId> {
        match self {
            Self::Cut { cut } => vec![ElementId(cut.element)],
            Self::Part(place) => place.part().into_iter().collect(),
            Self::Hole { hole } => vec![ElementId(hole.element)],
            Self::Crossing { crossing } => {
                let places = crossing.iter().flatten();
                places.filter_map(|place| place.part()).collect()
            }
            Self::Wall { .. } | Self::Side { .. } | Self::Newer(_) => Vec::new(),
        }
    }

    /// The numbers of walls, openings and the like that it names.
    pub fn say_numbers(&self, named: &mut Named) {
        match self {
            Self::Wall { wall } => {
                let (wall, opening) = wall.numbers();
                named.unit("wall", wall);
                opening
                    .into_iter()
                    .for_each(|own| named.unit("opening", own));
            }
            Self::Side { side } => side.say_numbers(named),
            _ => {}
        }
    }

    /// On a ground plan the wall and the opening that it hangs on.
    pub fn on_wall(&self) -> Option<(u32, Option<u32>)> {
        match self {
            Self::Wall { wall } => Some(wall.numbers()),
            _ => None,
        }
    }

    pub fn is_sound(&self) -> bool {
        match self {
            Self::Cut { cut } => cut.is_sound(),
            Self::Part(place) => place.is_sound(),
            Self::Hole { hole } => hole.rim.is_none_or(|rim| {
                // Of the length 1, and no number that is none.
                (DVec3::from_array(rim).length() - 1.0).abs() < 1e-3
            }),
            Self::Crossing { crossing } => crossing.iter().flatten().all(|own| own.is_sound()),
            Self::Wall { wall } => wall.is_sound(),
            Self::Side { side } => side.is_sound(),
            // What this version could read and did not is damaged.
            Self::Newer(own) => {
                if let Some(value) = own.get("cut") {
                    return !["at", "hole", "crossing", "wall", "side"]
                        .iter()
                        .any(|key| own.contains_key(*key))
                        && !Cut::damaged(value);
                }
                let known = ["at", "hole", "crossing", "wall"];
                let is_known = known.iter().any(|key| own.contains_key(*key));
                let side = own.get("side").map(on_side::is_damaged);
                !own.is_empty() && !side.unwrap_or(is_known)
            }
        }
    }
}
