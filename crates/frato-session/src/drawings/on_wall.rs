//! What a point on a ground plan hangs on where nothing is a part of its own: a wall, one of its layers, or an opening
//! in it. Along the wall and across it the point hangs on something each. If that is gone the point sleeps, and never
//! takes what is there instead.

use std::collections::BTreeSet;

use frato_command::Message;
use frato_geom::{DVec2, DVec3};
use frato_wall::{Layer, LayerRole, Opening, Wall, WallId, covered};
use serde::{Deserialize, Serialize};

use crate::doc::Doc;
use crate::ground_plan::{GroundAsk, height_of_cut};
use crate::recipe::Recipe;
use crate::tied::is_near;
use crate::wall_plan::{direction, inward};

/// A point this close to something of a wall is meant to be it, in mm.
pub(super) const MEANT: f64 = 0.5;
/// The layers of a covered wall reach so far into each other, and beyond its ends.
const INTO: f64 = 0.01;
/// A build-up has fewer layers than this.
pub(super) const MOST_LAYERS: usize = 1000;

pub(super) fn is_zero(by: &f64) -> bool {
    *by == 0.0
}

/// A point of a wall in plan. Its height is that of the cut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct OnWall {
    id: u32,
    along: Along,
    across: Across,
}

/// What it hangs on along the wall. Lengths go from the start to the end.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub(super) enum Along {
    /// So far from the start of the base line.
    Start {
        by: f64,
    },
    /// The same from its end; it is negative inside the wall.
    End {
        by: f64,
    },
    /// Where the face begins, as it is built at the corner.
    First,
    /// Where it ends.
    Last,
    /// The jamb of an opening that is nearer to the start of the wall.
    Near {
        opening: u32,
    },
    Far {
        opening: u32,
    },
    Middle {
        opening: u32,
    },
}

/// What it hangs on across the wall. The distance goes from the inside to the outside.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub(super) enum Across {
    /// Half way between the two faces.
    Axis,
    Inner {
        #[serde(default, skip_serializing_if = "is_zero")]
        by: f64,
    },
    Outer {
        #[serde(default, skip_serializing_if = "is_zero")]
        by: f64,
    },
    /// A face of a layer.
    Layer {
        /// Counted from the outside, from 1 on.
        place: usize,
        role: LayerRole,
        /// Another sheet in this place is another layer. Timbers of another grade are the same one.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        material: String,
        is_outer: bool,
    },
}

/// What of a wall a point misses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Lost {
    Wall(u32),
    /// The wall is there, but not on this plan.
    NotHere(u32),
    Opening {
        wall: u32,
        opening: u32,
    },
    HiddenOpening {
        wall: u32,
        opening: u32,
    },
    /// The wall does not reach there any more, along it or across it.
    End(u32),
    Thick(u32),
    /// The layer in this place, counted from the outside, is gone or another one.
    Layer {
        wall: u32,
        place: usize,
        /// Then it is called by that and not by its place.
        is_framing: bool,
    },
    Floor(u32),
    Roof(u32),
    /// The roof is there, but not this side of it, or not this part of a side that bends.
    RoofSide {
        roof: u32,
        side: u32,
    },
    /// The layer in this place, counted from above, is gone or another one.
    FloorLayer {
        floor: u32,
        place: usize,
        is_framing: bool,
    },
    RoofLayer {
        roof: u32,
        place: usize,
        is_framing: bool,
    },
    /// A wall or a roof is not there to be seen in this place of the view, or the section does not cut it there.
    Unseen {
        is_roof: bool,
        id: u32,
        at_cut: bool,
    },
}

/// How well a place fits what somebody pointed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Fit {
    /// It is something along the wall and across it.
    Corner,
    /// It is something in one of the two directions.
    Line,
    /// It only lies in the wall.
    Inside,
}

/// A face of a layer from end to end.
#[derive(Debug, Clone)]
pub(super) struct Face {
    pub across: Across,
    pub depth: f64,
    pub from: f64,
    pub to: f64,
    /// Among faces in one place the lower one counts.
    pub rank: usize,
}

/// A wall as it stands on the plan.
#[derive(Debug, Clone)]
pub(super) struct Standing {
    pub wall: Wall,
    pub way: DVec2,
    pub into: DVec2,
    pub faces: Vec<Face>,
    pub openings: Vec<Opening>,
}

/// The walls that a plan shows.
#[derive(Debug, Clone)]
pub(super) struct Walls {
    /// The height of the cut in the world. Seen from the side they have none, and it is 0.
    level: f64,
    pub own: Vec<Standing>,
    /// Those that are not on the plan.
    others: BTreeSet<u32>,
}

/// Which layer it is, apart from its place.
pub(super) fn kind_of(layer: &Layer) -> (LayerRole, String) {
    let material = match layer.role {
        LayerRole::Framing => String::new(),
        _ => layer.material.clone(),
    };
    (layer.role, material)
}

impl Standing {
    /// `covered` has the corners of its layers from the inside to the outside, as they are built at the corners.
    fn new(wall: &Wall, openings: &[Opening], covered: &[[DVec2; 4]]) -> Self {
        let (way, into) = (direction(wall), inward(wall));
        let count = wall.layers.len();
        let mut faces = Vec::new();
        let mut depth = 0.0;
        for (index, layer) in wall.layers.iter().enumerate() {
            let along = |at: DVec2| (at - wall.start).dot(way);
            let corners = covered.get(index).map(|corners| corners.map(along));
            let [a, b, c, d] = corners.map_or([0.0, wall.length(), wall.length(), 0.0], |own| {
                let [a, b, c, d] = own;
                [a + INTO, b - INTO, c - INTO, d + INTO]
            });
            let place = count - index;
            let bears = layer.role == LayerRole::Framing;
            let of_layer = |is_outer: bool| {
                let (role, material) = kind_of(layer);
                Across::Layer {
                    place,
                    role,
                    material,
                    is_outer,
                }
            };
            let rank = |is_face: bool| if is_face { 0 } else { 2 - usize::from(bears) };
            let (is_first, is_last) = (index == 0, index + 1 == count);
            faces.push(Face {
                across: if is_first {
                    Across::Inner { by: 0.0 }
                } else {
                    of_layer(false)
                },
                depth,
                from: a,
                to: b,
                rank: rank(is_first),
            });
            depth += layer.thickness;
            faces.push(Face {
                across: if is_last {
                    Across::Outer { by: 0.0 }
                } else {
                    of_layer(true)
                },
                depth,
                from: d,
                to: c,
                rank: rank(is_last),
            });
        }
        faces.push(Face {
            across: Across::Axis,
            depth: depth / 2.0,
            from: 0.0,
            to: wall.length(),
            rank: 3,
        });
        let openings = openings.iter().filter(|own| own.wall == wall.id);
        Self {
            wall: wall.clone(),
            way,
            into,
            faces,
            openings: openings.cloned().collect(),
        }
    }

    pub fn world(&self, along: f64, depth: f64) -> DVec2 {
        self.wall.start + self.way * along + self.into * depth
    }

    /// The jambs and the middles of its openings.
    pub fn stops(&self) -> impl Iterator<Item = (Along, f64)> + '_ {
        self.openings.iter().flat_map(|own| {
            let opening = own.id.0;
            [
                (Along::Near { opening }, own.position),
                (Along::Far { opening }, own.position + own.width),
                (Along::Middle { opening }, own.position + own.width / 2.0),
            ]
        })
    }

    /// As far from the nearer end as it is.
    pub fn end_at(&self, along: f64) -> Along {
        let length = self.wall.length();
        if along <= length / 2.0 {
            Along::Start { by: along }
        } else {
            Along::End { by: along - length }
        }
    }

    /// As far from the nearer face as it is.
    pub fn face_at(&self, depth: f64) -> Across {
        let thick = self.wall.thickness();
        if depth <= thick / 2.0 {
            Across::Inner { by: depth }
        } else {
            Across::Outer { by: depth - thick }
        }
    }

    /// A face of the layer in a place counted from the outside, whatever it is called now: it can have become the face of
    /// the wall, or have been that.
    fn face_of_layer(&self, across: &Across) -> Option<&Face> {
        let Across::Layer {
            place,
            role,
            material,
            is_outer,
        } = across
        else {
            return None;
        };
        let index = self.wall.layers.len().checked_sub(*place)?;
        let layer = self.wall.layers.get(index)?;
        // Each layer has its two faces in the list, the inner one first.
        let face = self.faces.get(2 * index + usize::from(*is_outer));
        face.filter(|_| kind_of(layer) == (*role, material.clone()))
    }

    /// Whether some face of it goes on to there.
    pub fn reaches(&self, along: f64) -> bool {
        let mut faces = self.faces.iter();
        faces.any(|face| (face.from - MEANT..=face.to + MEANT).contains(&along))
    }

    pub fn on(&self, along: Along, across: Across) -> OnWall {
        OnWall {
            id: self.wall.id.0,
            along,
            across,
        }
    }

    /// What a place of the plan is on this wall, and how far that is from it. None if it lies beside the wall.
    fn at(&self, place: DVec2) -> Option<(Fit, f64, OnWall)> {
        let off = place - self.wall.start;
        let (along, depth) = (off.dot(self.way), off.dot(self.into));
        if !(-MEANT..=self.wall.thickness() + MEANT).contains(&depth) {
            return None;
        }
        let is_in = |face: &Face| (face.from - MEANT..=face.to + MEANT).contains(&along);
        if !self.faces.iter().any(is_in) {
            return None;
        }
        // The nearest of all that is close enough, to a hundredth of a millimetre.
        let steps = |off: f64| (off.abs() * 100.0).round();
        let mut faces: Vec<&Face> = self.faces.iter().collect();
        faces.retain(|face| is_in(face) && (face.depth - depth).abs() <= MEANT);
        let ends = |face: &Face| {
            let ends = [(Along::First, face.from), (Along::Last, face.to)];
            let mut ends = ends
                .into_iter()
                .filter(|(_, at)| (at - along).abs() <= MEANT);
            // An axis ends nowhere to be seen.
            ends.next().filter(|_| face.across != Across::Axis)
        };
        faces.sort_by(|a, b| {
            let (a_end, b_end) = (ends(a).is_none(), ends(b).is_none());
            let by_depth = steps(a.depth - depth).total_cmp(&steps(b.depth - depth));
            by_depth.then(a_end.cmp(&b_end)).then(a.rank.cmp(&b.rank))
        });
        let face = faces.first().copied();
        let stops = self
            .stops()
            .filter(|(_, at)| (at - along).abs() <= MEANT)
            .min_by(|a, b| (a.1 - along).abs().total_cmp(&(b.1 - along).abs()));
        let stop = stops.or_else(|| face.and_then(ends));
        let off = |stop: Option<(Along, f64)>| {
            let stop = stop.map_or(0.0, |(_, at)| at - along);
            stop.hypot(face.map_or(0.0, |face| face.depth - depth))
        };
        Some(match (stop, face) {
            (Some((own, _)), Some(face)) => {
                (Fit::Corner, off(stop), self.on(own, face.across.clone()))
            }
            (Some((own, _)), None) => (Fit::Line, off(stop), self.on(own, self.face_at(depth))),
            (None, Some(face)) => {
                let own = self.end_at(along);
                (Fit::Line, off(None), self.on(own, face.across.clone()))
            }
            (None, None) => {
                let ends = [0.0, self.wall.length()];
                let is_end = ends.iter().any(|end| (end - along).abs() <= MEANT);
                let own = self.on(self.end_at(along), self.face_at(depth));
                let fit = if is_end { Fit::Line } else { Fit::Inside };
                (fit, 0.0, own)
            }
        })
    }

    /// What of this wall gives a place along a way in the plan, and how far that is to the side of the point.
    fn stations(&self, point: DVec2, way: DVec2, found: &mut Vec<(f64, usize, OnWall)>) {
        const SQUARE: f64 = 1e-6;
        let is_there = |at: DVec2| (at - point).dot(way).abs() < MEANT;
        let aside = |at: DVec2| (at - point).perp_dot(way).abs();
        let off = point - self.wall.start;
        if way.dot(self.into).abs() < SQUARE {
            // The jambs run square to the way: the nearest place of each is meant.
            let thick = self.wall.thickness();
            let depth = off.dot(self.into).max(0.0).min(thick);
            for (own, along) in self.stops() {
                let at = self.world(along, depth);
                if is_there(at) {
                    let face = if depth <= thick / 2.0 {
                        Across::Inner { by: 0.0 }
                    } else {
                        Across::Outer { by: 0.0 }
                    };
                    let rank = usize::from(matches!(own, Along::Middle { .. }));
                    found.push((aside(at), rank, self.on(own, face)));
                }
            }
        }
        let runs_across = way.dot(self.way).abs() < SQUARE;
        for face in &self.faces {
            let rank = 2 + face.rank;
            if face.across != Across::Axis {
                for (own, along) in [(Along::First, face.from), (Along::Last, face.to)] {
                    let at = self.world(along, face.depth);
                    if is_there(at) {
                        found.push((aside(at), rank, self.on(own, face.across.clone())));
                    }
                }
            }
            if runs_across {
                let along = off.dot(self.way).max(face.from).min(face.to);
                let at = self.world(along, face.depth);
                if is_there(at) {
                    let own = self.on(self.end_at(along), face.across.clone());
                    found.push((aside(at), rank + 4, own));
                }
            }
        }
    }
}

impl Walls {
    /// Those that a ground plan shows, and that there are others. None if it shows none.
    pub fn of(ask: &GroundAsk, shown: &[&Wall], doc: &Doc) -> Option<Self> {
        let level = height_of_cut(ask, shown)?;
        let is_shown = |id: WallId| shown.iter().any(|own| own.id == id);
        Some(Self::among(is_shown, level, doc))
    }

    /// Those of the drawing that a plan shows, and that there are others.
    pub fn among(is_shown: impl Fn(WallId) -> bool, level: f64, doc: &Doc) -> Self {
        let (mut own, mut others) = (Vec::new(), BTreeSet::new());
        for construction in doc.constructions.iter() {
            let Recipe::Walls(plan) = &construction.recipe else {
                continue;
            };
            let set = &plan.set;
            let covered = covered(set).unwrap_or_default();
            for wall in &set.walls {
                if !is_shown(wall.id) {
                    others.insert(wall.id.0);
                    continue;
                }
                let layers = covered.iter().find(|(id, _)| *id == wall.id);
                let layers = layers.map_or(&[][..], |(_, layers)| layers.as_slice());
                own.push(Standing::new(wall, &set.openings, layers));
            }
        }
        Self { level, own, others }
    }

    /// A wall by its number, or why it is not on the plan.
    pub fn get(&self, wall: u32) -> Result<&Standing, Lost> {
        let own = self.own.iter().find(|own| own.wall.id.0 == wall);
        own.ok_or_else(|| {
            if self.others.contains(&wall) {
                Lost::NotHere(wall)
            } else {
                Lost::Wall(wall)
            }
        })
    }

    /// Whether the plan shows a wall.
    pub fn has(&self, wall: u32) -> bool {
        self.own.iter().any(|own| own.wall.id.0 == wall)
    }

    /// The height of the cut.
    pub fn level(&self) -> f64 {
        self.level
    }

    /// What somebody points at on the walls. Corners come before what is something in one direction only.
    pub fn at(&self, point: DVec3) -> Option<(Fit, OnWall)> {
        let own = self.own.iter();
        let own = own.filter_map(|own| own.at(point.truncate()));
        let best = own.min_by(|a, b| {
            let steps = |off: f64| (off * 100.0).round();
            let by_fit = a.0.cmp(&b.0);
            by_fit
                .then(steps(a.1).total_cmp(&steps(b.1)))
                .then(a.2.id.cmp(&b.2.id))
        });
        best.map(|(fit, _, own)| (fit, own))
    }

    /// What on the walls gives a place of a dimension line that runs along a way, the nearest to the point first.
    pub fn station(&self, point: DVec3, way: DVec3) -> Option<OnWall> {
        let way = way.truncate().try_normalize()?;
        let mut found = Vec::new();
        for own in &self.own {
            own.stations(point.truncate(), way, &mut found);
        }
        let best = found.into_iter().min_by(|a, b| {
            let steps = |off: f64| (off * 10.0).round();
            let by_way = steps(a.0).total_cmp(&steps(b.0));
            by_way.then(a.1.cmp(&b.1)).then(a.2.id.cmp(&b.2.id))
        });
        best.map(|(.., own)| own)
    }

    /// Lines to catch at that are not drawn: the axes of the walls and the middles of their openings.
    pub fn unseen_lines(&self) -> Vec<[DVec3; 2]> {
        let lines = self.own.iter().flat_map(|own| {
            let thick = own.wall.thickness();
            let axis = [0.0, own.wall.length()].map(|along| own.world(along, thick / 2.0));
            let stops = own.stops();
            let middles = stops.filter(|(own, _)| matches!(own, Along::Middle { .. }));
            let middles = middles.map(|(_, at)| [0.0, thick].map(|depth| own.world(at, depth)));
            std::iter::once(axis).chain(middles).collect::<Vec<_>>()
        });
        let level = self.level;
        lines.map(|line| line.map(|at| at.extend(level))).collect()
    }

    /// The two jambs of each opening, from the inside of the wall to the outside.
    pub fn jambs(&self) -> Vec<[[DVec3; 2]; 2]> {
        let level = self.level;
        let openings = self.own.iter().flat_map(|own| {
            let thick = own.wall.thickness();
            own.openings.iter().map(move |opening| {
                let ends = [opening.position, opening.position + opening.width];
                ends.map(|at| [0.0, thick].map(|depth| own.world(at, depth).extend(level)))
            })
        });
        openings.collect()
    }
}

impl Lost {
    /// How its wall is called.
    pub fn called(id: u32, walls: Option<&Walls>) -> (String, String) {
        let mut own = walls.into_iter().flat_map(|walls| &walls.own);
        let own = own.find(|own| own.wall.id.0 == id);
        let name = own.map_or("", |own| own.wall.name.trim());
        if name.is_empty() {
            (format!("wall {id}"), format!("Wand {id}"))
        } else {
            (format!("wall “{name}”"), format!("Wand „{name}“"))
        }
    }

    /// What is missing, by its name.
    pub fn said(self, walls: Option<&Walls>) -> Message {
        match self {
            Lost::Wall(id) => Message::new(
                format!("Wall {id} is no longer there."),
                format!("Die Wand {id} gibt es nicht mehr."),
            ),
            Lost::NotHere(id) => Message::new(
                format!("Wall {id} is not on this plan any more."),
                format!("Die Wand {id} ist nicht mehr auf diesem Plan."),
            ),
            Lost::Opening { wall, opening } => {
                let (en, de) = Self::called(wall, walls);
                Message::new(
                    format!("Opening {opening} in {en} is no longer there."),
                    format!("Die Öffnung {opening} in der {de} gibt es nicht mehr."),
                )
            }
            Lost::HiddenOpening { wall, opening } => {
                let (en, de) = Self::called(wall, walls);
                Message::new(
                    format!("This view no longer shows opening {opening} in {en}."),
                    format!("Diese Ansicht zeigt die Öffnung {opening} in der {de} nicht mehr."),
                )
            }
            Lost::End(wall) => {
                let (en, de) = Self::called(wall, walls);
                Message::new(
                    format!("That place lies beyond the end of {en} now."),
                    format!("Die {de} ist dort zu Ende."),
                )
            }
            Lost::Thick(wall) => {
                let (en, de) = Self::called(wall, walls);
                Message::new(
                    format!("That place lies outside of {en} now."),
                    format!("Die {de} ist nicht mehr so dick."),
                )
            }
            Lost::Layer {
                wall,
                is_framing: true,
                ..
            } => {
                let (en, de) = Self::called(wall, walls);
                Message::new(
                    format!("The studs of {en} are gone, or there are several layers of them."),
                    format!(
                        "Die Ständer der {de} gibt es nicht mehr, oder es sind mehrere Lagen davon da."
                    ),
                )
            }
            Lost::FloorLayer {
                floor,
                is_framing: true,
                ..
            } => Message::new(
                format!(
                    "The joists of floor {floor} are gone, or there are several layers of them."
                ),
                format!(
                    "Die Balkenlage der Decke {floor} gibt es nicht mehr, oder es sind mehrere davon da."
                ),
            ),
            Lost::RoofLayer {
                roof,
                is_framing: true,
                ..
            } => Message::new(
                format!(
                    "The rafters of roof {roof} are gone, or there are several layers of them."
                ),
                format!(
                    "Die Sparrenlage am Dach {roof} gibt es nicht mehr, oder es sind mehrere davon da."
                ),
            ),
            Lost::Unseen {
                is_roof,
                id,
                at_cut,
            } => {
                let (en, de) = if is_roof {
                    (format!("roof {id}"), format!("das Dach {id}"))
                } else {
                    let (en, de) = Self::called(id, walls);
                    (en, format!("die {de}"))
                };
                if at_cut {
                    Message::new(
                        format!("The measured point on {en} is no longer visible in the section."),
                        format!("Der Schnitt zeigt {de} am Maßpunkt nicht mehr."),
                    )
                } else {
                    Message::new(
                        format!("This point no longer lies on a visible part of {en}."),
                        format!("Hier lässt sich der Maßpunkt nicht mehr an {de} hängen."),
                    )
                }
            }
            Lost::Layer { wall, place, .. } => {
                let (en, de) = Self::called(wall, walls);
                Message::new(
                    format!(
                        "Layer {place} of {en}, counted from the outside, is gone or another one."
                    ),
                    format!(
                        "Die {place}. Schicht der {de}, von außen gezählt, gibt es nicht mehr, oder dort ist eine andere."
                    ),
                )
            }
            Lost::Floor(id) => Message::new(
                format!("Floor {id} no longer carries this point in this view."),
                format!("Die Decke {id} trägt diesen Maßpunkt in dieser Ansicht nicht mehr."),
            ),
            Lost::Roof(id) => Message::new(
                format!("Roof {id} is no longer there."),
                format!("Das Dach {id} gibt es nicht mehr."),
            ),
            Lost::RoofSide { roof, side } => Message::new(
                format!("Side {side} of roof {roof} is no longer there."),
                format!("Die Seite {side} am Dach {roof} gibt es nicht mehr."),
            ),
            Lost::FloorLayer { floor, place, .. } => Message::new(
                format!(
                    "Layer {place} of floor {floor}, counted from above, is gone or another one."
                ),
                format!(
                    "Die {place}. Schicht der Decke {floor}, von oben gezählt, gibt es nicht mehr, oder dort ist eine andere."
                ),
            ),
            Lost::RoofLayer { roof, place, .. } => Message::new(
                format!(
                    "Layer {place} of roof {roof}, counted from above, is gone or another one."
                ),
                format!(
                    "Die {place}. Schicht am Dach {roof}, von oben gezählt, gibt es nicht mehr, oder dort ist eine andere."
                ),
            ),
        }
    }
}

impl OnWall {
    /// Where it is in the world, or what of the wall is missing.
    pub(super) fn now(&self, walls: &Walls) -> Result<DVec3, Lost> {
        let own = walls.get(self.id)?;
        let mut faces = own.faces.iter();
        let (face, by) = match &self.across {
            Across::Inner { by } => (faces.next(), *by),
            Across::Outer { by } => {
                let is_outer = |face: &&Face| matches!(face.across, Across::Outer { .. });
                (faces.find(is_outer), *by)
            }
            Across::Axis => (faces.find(|face| face.across == Across::Axis), 0.0),
            across @ Across::Layer { .. } => (own.face_of_layer(across), 0.0),
        };
        let face = face.ok_or(match self.across {
            // Here only its place counts, so the studs may well be there in another one.
            Across::Layer { place, .. } => Lost::Layer {
                wall: self.id,
                place,
                is_framing: false,
            },
            _ => Lost::Wall(self.id),
        })?;
        let stop = |opening: u32| {
            let mut all = own.openings.iter();
            let own = all.find(|own| own.id.0 == opening);
            own.ok_or(Lost::Opening {
                wall: self.id,
                opening,
            })
        };
        let along = match self.along {
            Along::Start { by } => by,
            Along::End { by } => own.wall.length() + by,
            Along::First => face.from,
            Along::Last => face.to,
            Along::Near { opening } => stop(opening)?.position,
            Along::Far { opening } => {
                let own = stop(opening)?;
                own.position + own.width
            }
            Along::Middle { opening } => {
                let own = stop(opening)?;
                own.position + own.width / 2.0
            }
        };
        if !own.reaches(along) {
            return Err(Lost::End(self.id));
        }
        let depth = face.depth + by;
        if !(-MEANT..=own.wall.thickness() + MEANT).contains(&depth) {
            return Err(Lost::Thick(self.id));
        }
        Ok(own.world(along, depth).extend(walls.level))
    }

    /// What it hangs on along the wall, in the words of an answer.
    pub(super) fn said(&self, walls: &Walls) -> Message {
        let (en, de) = Lost::called(self.id, Some(walls));
        match self.along {
            Along::Start { .. } | Along::End { .. } => Message::new(
                format!("{en}, by its distance from the end"),
                format!("{de}, mit Abstand vom Ende"),
            ),
            Along::First | Along::Last => Message::new(en, de),
            Along::Near { opening } | Along::Far { opening } => Message::new(
                format!("jamb of opening {opening} in {en}"),
                format!("Leibung der Öffnung {opening} in der {de}"),
            ),
            Along::Middle { opening } => Message::new(
                format!("middle of opening {opening} in {en}"),
                format!("Mitte der Öffnung {opening} in der {de}"),
            ),
        }
    }

    /// The numbers of its wall and its opening.
    pub fn numbers(&self) -> (u32, Option<u32>) {
        let opening = match self.along {
            Along::Near { opening } | Along::Far { opening } | Along::Middle { opening } => {
                Some(opening)
            }
            _ => None,
        };
        (self.id, opening)
    }

    pub fn is_sound(&self) -> bool {
        let is_near = |by: f64| is_near(&[by, 0.0, 0.0]);
        let along = match self.along {
            Along::Start { by } | Along::End { by } => is_near(by),
            _ => true,
        };
        along
            && match &self.across {
                Across::Axis => true,
                Across::Inner { by } | Across::Outer { by } => is_near(*by),
                Across::Layer { place, .. } => (1..=MOST_LAYERS).contains(place),
            }
    }
}
