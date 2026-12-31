//! What work on a line of timbers belongs to, as somebody sees it and says it: the parameters `tied`, `tied_start` and
//! `tied_end`. Whose stop an end of a piece is, the line itself decides, see [`frato_timber::line`].

use std::collections::BTreeMap;

use frato_command::{Choice, CommandError, Fallback, Message, ParamKind, ParamSpec};
use frato_timber::{
    Binding, Bound, BoundTo, Chamfer, EdgeStop, ElementId, Face, Joint, JointId, JointParams,
};
use serde_json::{Value, json};

use crate::commands::model_error;
use crate::doc::Doc;
use crate::joints::{end_key, end_of};
use crate::params::{Args, bad};
use crate::recipe::Recipe;
use crate::specs::{choice, p};

const FREE: Choice = choice("free", "Free", "Frei");
const START: Choice = choice("start", "Start", "Anfang");
const END: Choice = choice("end", "End", "Ende");

pub(crate) const TIED: ParamSpec = p(
    "tied",
    "Reference (the end of this piece that the work goes with)",
    "Bezug (Ende dieses Stücks, mit dem die Bearbeitung mitgeht)",
    ParamKind::Choice(&[FREE, START, END]),
    Fallback::Optional,
);
pub(crate) const TIED_START: ParamSpec = p(
    "tied_start",
    "Reference at the start (of work that is open at both ends)",
    "Bezug am Anfang (wenn die Bearbeitung an beiden Enden offen ist)",
    ParamKind::Choice(&[FREE, START]),
    Fallback::Optional,
);
pub(crate) const TIED_END: ParamSpec = p(
    "tied_end",
    "Reference at the end (of work that is open at both ends)",
    "Bezug am Ende (wenn die Bearbeitung an beiden Enden offen ist)",
    ParamKind::Choice(&[FREE, END]),
    Fallback::Optional,
);

const NAMES: [&str; 3] = ["tied", "tied_start", "tied_end"];

/// What a command says about its references: `tied`, `tied_start`, `tied_end`; nothing for most.
#[derive(Clone, Copy, Default)]
pub(crate) struct Ties([Option<&'static str>; 3]);

impl Ties {
    pub(crate) fn of(args: &Args) -> Self {
        // Taking a reference away makes the work free.
        Self(NAMES.map(|name| args.choice(name).or(args.is_clear(name).then_some("free"))))
    }

    pub(crate) fn alone(args: &Args) -> bool {
        args.names().iter().all(|name| NAMES.contains(name))
    }

    /// Writes the reference of a joint that is there, and moves nothing. A value that `was` had already is no choice:
    /// it keeps its owner.
    pub(crate) fn set(
        mut self,
        doc: &mut Doc,
        id: JointId,
        was: Option<&Joint>,
    ) -> Result<(), CommandError> {
        use Binding::{Edge, Roof, Single};
        let Some(joint) = doc.model.joint(id) else {
            return Err(model_error(frato_timber::ModelError::UnknownJoint(id)));
        };
        let was = was.filter(|was| was.carrier() == joint.carrier());
        let was = was.and_then(|was| was.bound.clone());
        let had = was.as_ref().map(stored).unwrap_or_default();
        let mut same = [false; 3];
        for ((said, had), same) in self.0.iter_mut().zip(&had).zip(&mut same) {
            *same = said.is_some() && *said == had.as_ref().map(key_of);
            if *same {
                *said = None;
            }
        }
        let [one, start, end] = self.0;
        let [same_one, same_start, same_end] = same;
        let old = match (was, joint.bound.clone()) {
            (Some(Edge { to: a, far: b }), Some(Edge { to, far })) => Some(Edge {
                to: if same_start { a } else { to },
                far: if same_end { b } else { far },
            }),
            (Some(Single { to }), Some(Single { .. })) if same_one => Some(Single { to }),
            (_, old) => old,
        };
        let joint = joint.clone();
        doc.model.set_bound(id, old.clone());
        let mut said = NAMES.into_iter().zip(self.0);
        let Some((name, _)) = said.find(|(_, key)| key.is_some()) else {
            return Ok(());
        };
        let timber = joint.carrier();
        let called = timber.map_or_else(String::new, |id| doc.model.called(id));
        let no = |name: &str, en: &str, de: &str| {
            Err(bad(
                name,
                format!("{called}: {en}"),
                format!("{called}: {de}"),
            ))
        };
        if !joint.on_line() || joint.elements().len() > 1 {
            let en = "this work goes with its timbers and has no reference of its own.";
            let de = "Diese Bearbeitung geht mit ihren Hölzern und hat keinen eigenen Bezug.";
            return no(name, en, de);
        }
        let own = timber.filter(|id| lines(doc).contains_key(id));
        let Some(stops) = own.and_then(|id| stops_of(doc, id)) else {
            let en = "only work on a wall plate, joist, rafter or batten of a wall, floor or roof has a reference, as long as nobody has turned the timber round.";
            let de = "Einen Bezug hat nur eine Bearbeitung an Schwelle, Rähm, Deckenbalken, Sparren oder Latte einer Wand, einer Decke oder eines Dachs, solange das Holz nicht von Hand umgedreht ist.";
            return no(name, en, de);
        };
        let is_pair = matches!(old, Some(Edge { .. }));
        if !is_pair && frato_timber::line::reference(&joint.params, &doc.model).is_some() {
            let en = "this notch is open at one end and always goes with that end.";
            let de = "Diese Aussparung ist an einem Ende offen und geht immer mit diesem Ende.";
            return no(name, en, de);
        }
        let stop = |name: &str, key: &str| {
            let [start, end] = &stops;
            match if key == "start" { start } else { end } {
                _ if key == "free" => Ok(EdgeStop::Free),
                EdgeStop::Free => {
                    let en = "nothing that work could go with ends this piece there.";
                    let de = "Dort endet dieses Stück an nichts, womit eine Bearbeitung mitgehen könnte.";
                    no(name, en, de).map(|()| EdgeStop::Free)
                }
                stop => Ok(stop.clone()),
            }
        };
        let named = one.filter(|key| *key != "free").map(end_of);
        // Without a reference, or with one in the words of the roof, it is found as for new work.
        if !matches!(old, Some(Edge { .. } | Single { .. })) {
            doc.model.bind(id, None, named);
            crate::constructions::tie(doc, std::iter::once(id), named);
        }
        let now = doc.model.joint(id).and_then(|joint| joint.bound.clone());
        let next = match (now, one) {
            (Some(Edge { .. }), Some(_)) => {
                let en = "this work has two ends; give `tied_start` or `tied_end`.";
                let de = "Diese Bearbeitung hat zwei Enden; `tied_start` oder `tied_end` angeben.";
                return no(name, en, de);
            }
            (Some(Edge { to, far }), None) => Edge {
                to: start.map_or(Ok(to), |key| stop("tied_start", key))?,
                far: end.map_or(Ok(far), |key| stop("tied_end", key))?,
            },
            (Some(Single { .. }), Some(key)) if start.or(end).is_none() => {
                let to = stop(name, key)?;
                Single { to }
            }
            // On a rafter in one piece the words of the roof stand for the same.
            (Some(Roof(bound)), Some(key)) if start.or(end).is_none() => {
                stop(name, key)?;
                let to = named.map_or(BoundTo::Place, |_| bound.to);
                let is_named = true;
                Roof(Bound {
                    to,
                    is_named,
                    ..bound
                })
            }
            _ => {
                let name = if start.is_some() {
                    "tied_start"
                } else {
                    "tied_end"
                };
                let en = "this work has one reference only; give `tied`.";
                let de = "Diese Bearbeitung hat nur einen Bezug; `tied` angeben.";
                return no(name, en, de);
            }
        };
        doc.model.set_bound(id, Some(next));
        let rests = |joint: &Joint| joint.rests(&doc.model);
        if doc.model.joint(id).map(rests)
            != Some(
                Joint {
                    bound: old,
                    ..joint
                }
                .rests(&doc.model),
            )
        {
            let en = "this work reaches beyond the piece now, and with that reference the wood would be cut differently. Change its measures first.";
            let de = "Diese Bearbeitung reicht gerade über das Stück hinaus, und mit diesem Bezug würde das Holz anders geschnitten. Erst ihre Maße ändern.";
            return no(name, en, de);
        }
        Ok(())
    }
}

fn key_of(stop: &EdgeStop) -> &'static str {
    match stop {
        EdgeStop::Free => "free",
        _ => end_key(stop.end()),
    }
}

/// What a binding says in each of the three parameters.
fn stored(bound: &Binding) -> [Option<EdgeStop>; 3] {
    use BoundTo::{Foot, FromRidge, FromWall, Place, Start};
    match bound {
        Binding::Edge { to, far } => [None, Some(to.clone()), Some(far.clone())],
        Binding::Single { to } => [Some(to.clone()), None, None],
        Binding::Roof(bound) => {
            let to = match bound.to {
                Place | FromWall | FromRidge => EdgeStop::Free,
                Start | Foot => EdgeStop::LineStart,
                _ => EdgeStop::LineEnd,
            };
            [Some(to), None, None]
        }
    }
}

/// The timbers that lie in a line as the program built it, and whether openings or dormers can end them. One that
/// somebody turned round is not among them: its start and end are no longer those of the line.
pub(crate) fn lines(doc: &Doc) -> BTreeMap<ElementId, bool> {
    let mut found = BTreeMap::new();
    for own in doc.constructions.iter() {
        for (key, id) in own.part_keys() {
            let Some(element) = doc.model.element(id) else {
                continue;
            };
            let along = element.frame.x();
            let flat = along.truncate();
            let last = key.rsplit('/').next().unwrap_or_default();
            let lies = match &own.recipe {
                Recipe::Walls(plan) if last.contains("-plate") => {
                    let number = key.strip_prefix('w').and_then(|key| key.split('/').next());
                    let wall = number.and_then(|n| plan.wall(n.parse().ok()?));
                    wall.is_some_and(|wall| flat.dot(wall.end - wall.start) > 0.0)
                }
                Recipe::Floor(floor) => last.starts_with("joist") && flat.dot(floor.along) > 0.0,
                Recipe::Roof(roof) if last.starts_with("batten") && along.z.abs() < 1e-6 => {
                    // Level battens run along the eaves of their side, with the slope to their left.
                    let step = key.split('/').nth(1).unwrap_or_default();
                    if let Some(side) = step.strip_prefix('s') {
                        let id = side.split(['-', '.']).next().and_then(|id| id.parse().ok());
                        let at = roof.sides.iter().position(|side| Some(side.id) == id);
                        let mut ends = roof.corners.iter().cycle().skip(at.unwrap_or(0));
                        let eaves = ends.next().zip(ends.next());
                        at.is_some() && eaves.is_some_and(|(a, b)| flat.dot(*b - *a) > 0.0)
                    } else {
                        // On a dormer the way up the slope and the outside tell it.
                        element.frame.y().z > 1e-6 && element.frame.z().z > 0.0
                    }
                }
                Recipe::Roof(_) => {
                    (key.contains("/rafter/") || last.starts_with("batten")) && along.z > -1e-6
                }
                _ => false,
            };
            let gaps = matches!(&own.recipe, Recipe::Roof(roof) if !(roof.openings.is_empty() && roof.dormers.is_empty()));
            if lies {
                found.insert(id, gaps);
            }
        }
    }
    found
}

/// Whose stops the timber begins and ends at; `None` for a timber of no line. Of all work only a chamfer has both, so one
/// is tried on a copy.
fn stops_of(doc: &Doc, timber: ElementId) -> Option<[EdgeStop; 2]> {
    let mut trial = doc.clone();
    let chamfer = Chamfer {
        edge: [Face::ZMax, Face::YMax],
        size: 1.0,
        angle: std::f64::consts::FRAC_PI_4,
        stops: [0.0; 2],
    };
    let cut = chamfer.recess(timber, trial.model.element(timber)?).ok()?;
    let id = trial.model.add_joint(JointParams::Recess(cut)).ok()?;
    let mut found = crate::constructions::edges(&trial, std::iter::once(id), false, None);
    match found.remove(&id)? {
        Binding::Edge { to, far } => Some([to, far]),
        _ => None,
    }
}

/// The references as values of the command that made the joint, and the word that says whose stop each one is. Work
/// without a stored reference, or that can have none, says nothing.
pub(crate) fn shown(
    doc: &Doc,
    lines: &BTreeMap<ElementId, bool>,
    joint: &Joint,
    params: &mut Value,
) -> Vec<(&'static str, Message)> {
    let own = joint.carrier().filter(|_| joint.elements().len() == 1);
    let Some((id, gaps)) = own.and_then(|id| Some((id, *lines.get(&id)?))) else {
        return Vec::new();
    };
    let of_roof = match &joint.bound {
        Some(Binding::Roof(bound)) => Some(bound.to),
        _ => None,
    };
    if of_roof.is_some() {
        // Cuts and steps go with their end, whatever is written.
        let is_notch = matches!(joint.params, JointParams::Recess(_));
        if !is_notch || frato_timber::line::reference(&joint.params, &doc.model).is_some() {
            return Vec::new();
        }
        // An older drawing says `end` where a dormer ends the rafter.
        let at_gap = |[start, end]: [EdgeStop; 2]| match of_roof {
            Some(BoundTo::Start) => start != EdgeStop::LineStart,
            Some(BoundTo::End) => end != EdgeStop::LineEnd,
            _ => false,
        };
        if gaps
            && matches!(of_roof, Some(BoundTo::Start | BoundTo::End))
            && stops_of(doc, id).is_none_or(at_gap)
        {
            return Vec::new();
        }
    }
    let all = joint.bound.as_ref().map(stored).unwrap_or_default();
    let said = NAMES
        .into_iter()
        .zip(all)
        .filter_map(|(name, stop)| Some((name, stop?)));
    let written = said.map(|(name, stop)| {
        if let Some(map) = params.as_object_mut() {
            map.insert(name.to_owned(), json!(key_of(&stop)));
        }
        (name, word(&stop))
    });
    written.collect()
}

fn word(stop: &EdgeStop) -> Message {
    let (en, de, number) = match stop {
        EdgeStop::Free => return Message::new("free", "frei"),
        EdgeStop::LineStart | EdgeStop::LineEnd => return Message::new("timber end", "Holzende"),
        EdgeStop::Joint { .. } => return Message::new("joint", "Stoß"),
        EdgeStop::Opening { number, .. } => ("opening", "Öffnung", number),
        EdgeStop::Dormer { number, .. } => ("dormer", "Gaube", number),
        EdgeStop::Girder { number, .. } => ("girder", "Unterzug", number),
    };
    Message::new(format!("{en} {number}"), format!("{de} {number}"))
}
