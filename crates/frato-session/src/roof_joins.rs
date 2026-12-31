//! `roof.join`: a side roof that runs on until it meets a main roof. Both stay constructions; where they meet
//! is worked out anew whenever one of them changes. Specification: `docs/specs/roof.md`, section 7.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome, ParamKind,
};
use frato_geom::DVec2;
use frato_roof::{
    Abutment, Cladding, Cover, MAX_ABUTMENTS, Meeting, Roof, RoofError, ValleyBoard, meet,
};
use frato_timber::{ElementId, Kind, Model};
use frato_wall::Wall;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::refused;
use crate::constructions::{Change, Construction, rework};
use crate::doc::Doc;
use crate::fit::say_lengths;
use crate::gables::studs;
use crate::params::{Args, bad};
use crate::recipe::{Numbers, Plans, Recipe};
use crate::roof_plan::RoofPlan;
use crate::roof_walls::{AtCorner, at_corners};
use crate::roofs::{OF_ROOF, answer, change_roofs, roofs_of, unknown_roof};
use crate::session::Session;
use crate::specs::{p, spec, t};
use crate::wall_plan::{direction, inward};
use crate::walls::{count, length, walls_of};

/// So many side roofs may end at one main roof.
pub(crate) const MAX_COVERED: usize = 100;
/// A wall stands under the edge of a roof if it is not further from it than this, in mm.
const NEAR: f64 = 1.0;

/// A side at which a roof runs on until it reaches another one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Join {
    /// The number of the main roof.
    pub roof: u32,
    /// The number of the side.
    pub side: u32,
    pub board: ValleyBoard,
    /// Where they meet; none as long as they do not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Abutment>,
    /// Whether the plates end before the outer layers of the main wall. Found when somebody joined the roofs: a join
    /// that was made without it stays so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub before_layers: bool,
}

/// What a side roof takes from the main roof it ends at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Covered {
    /// The number of the side roof.
    pub roof: u32,
    pub cover: Cover,
}

pub(crate) const JOIN: CommandSpec = spec(
    "roof.join",
    t("joinroofs", "dachverschneiden"),
    t("Join roofs", "Dächer verschneiden"),
    t(
        "Lets a side roof run on until it meets a main roof, for example over a wing or a cross gable. The rafters of the main roof run through. Boards lie on them along the valleys, and the jack rafters of the side roof stand on those. Choose both roofs; the lower one ends at the higher one. Whenever one of them changes or moves, the place where they meet is worked out anew.",
        "Lässt ein Nebendach weiterlaufen, bis es auf ein Hauptdach trifft, zum Beispiel über einem Anbau oder Zwerchhaus. Die Sparren des Hauptdachs laufen durch. Darauf liegen entlang der Kehlen Bohlen, auf denen die Schifter des Nebendachs stehen. Wähle beide Dächer; das niedrigere endet am höheren. Ändert oder verschiebt sich eines davon, wird der Anschluss neu berechnet.",
    ),
    CommandGroup::Modify,
    None,
    &[
        OF_ROOF,
        length(
            "thickness",
            "Thickness of the valley boards (0 for none)",
            "Dicke der Kehlbohlen (0: keine)",
        ),
        length(
            "width",
            "Width of the valley boards (without one, as wide as needed)",
            "Breite der Kehlbohlen (ohne Angabe so breit wie nötig)",
        ),
        count("roof", "Number of the side roof", "Nummer des Nebendachs"),
        count("main", "Number of the main roof", "Nummer des Hauptdachs"),
        count(
            "side",
            "Number of the side that ends at the main roof",
            "Nummer der Seite, die am Hauptdach endet",
        ),
        p(
            "remove",
            "Part the roofs",
            "Dächer trennen",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
    ],
);

/// The name of a roof in messages, in both languages.
fn named(plan: &RoofPlan) -> [String; 2] {
    [Language::English, Language::German].map(|language| plan.title(language))
}

fn said(error: &RoofError) -> Message {
    Message::new(error.to_string(), error.german())
}

/// The more a reason says about the roofs, the lower.
fn rank(error: &RoofError) -> u8 {
    match error {
        RoofError::SideRoofHigher { .. } | RoofError::SideRoofLower { .. } => 0,
        RoofError::ValleyOver { .. } | RoofError::SideRoofBeside => 1,
        RoofError::NoStraightEnd { .. } => 3,
        RoofError::RoofsApart => 4,
        _ => 2,
    }
}

impl RoofPlan {
    /// Where it ends at main roofs.
    pub(crate) fn abutments(&self) -> Vec<Abutment> {
        let ends = self.joins.iter().filter_map(|join| join.end.clone());
        ends.collect()
    }

    /// What its side roofs take from it.
    pub(crate) fn covers(&self) -> Vec<Cover> {
        let covers = self.covered.iter().map(|covered| covered.cover.clone());
        covers.collect()
    }

    /// The surfaces at which side roofs may end: as one sees them, but whole under other side roofs.
    fn for_side_roofs(&self) -> Result<Roof, Message> {
        let roof = self.whole()?.ending_at(&self.abutments());
        roof.map_err(|error| said(&error))
    }

    fn place_of_side(&self, id: u32) -> Option<usize> {
        self.sides.iter().position(|side| side.id == id)
    }

    /// The numbers of the roofs in its joins, for a copy.
    pub(crate) fn renumber_joins(&mut self, numbers: &Numbers) {
        let joins = self.joins.iter_mut().map(|join| &mut join.roof);
        let covered = self.covered.iter_mut().map(|covered| &mut covered.roof);
        for roof in joins.chain(covered) {
            if let Some(new) = numbers.get(&("roof", *roof)) {
                *roof = *new;
            }
        }
    }

    /// Where it ends at other roofs, and which ones end at it.
    pub(crate) fn join_views(&self) -> (Vec<Value>, Vec<u32>) {
        let views = self.joins.iter().map(|join| {
            json!({
                "roof": join.roof,
                "side": join.side,
                "board": join.board,
                "meets": join.end.is_some(),
            })
        });
        let side_roofs = self.covered.iter().map(|covered| covered.roof);
        (views.collect(), side_roofs.collect())
    }
}

/// Works out again where the roofs meet, the main roofs first. Roofs that no longer meet end where they did
/// without each other, until they meet again.
pub(crate) fn follow(plans: &mut Plans, notes: &mut Vec<Message>) {
    let is_plain = |roof: &RoofPlan| roof.joins.is_empty() && roof.covered.is_empty();
    if roofs_of(plans).all(is_plain) {
        return;
    }
    let all = roofs_of(plans).map(|roof| (roof.number, roof.clone()));
    let mut roofs: BTreeMap<u32, RoofPlan> = all.collect();
    let names: BTreeMap<u32, [String; 2]> =
        roofs.iter().map(|(n, roof)| (*n, named(roof))).collect();
    for (number, roof) in &mut roofs {
        roof.covered.clear();
        let [en, de] = named(roof);
        let sides: BTreeSet<u32> = roof.sides.iter().map(|side| side.id).collect();
        roof.joins.retain(|join| {
            let is_there = names.contains_key(&join.roof) && join.roof != *number;
            if !is_there {
                notes.push(Message::new(
                    format!("The main roof of {en} is gone; it ends at its own side again."),
                    format!(
                        "Das Hauptdach von {de} ist weg. Es endet wieder an seiner eigenen Seite."
                    ),
                ));
            } else if !sides.contains(&join.side) {
                notes.push(Message::new(
                    format!("The side of {en} that ended at the main roof is gone."),
                    format!("Die Seite von {de}, die am Hauptdach endete, gibt es nicht mehr."),
                ));
            }
            is_there && sides.contains(&join.side)
        });
    }
    let mut waiting: BTreeSet<u32> = roofs.keys().copied().collect();
    while !waiting.is_empty() {
        // One whose main roofs are done; none in a ring, which no command makes.
        let is_next = |number: &&u32| {
            let roof = roofs.get(*number);
            roof.is_some_and(|roof| roof.joins.iter().all(|join| !waiting.contains(&join.roof)))
        };
        let Some(number) = waiting.iter().find(is_next).copied() else {
            break;
        };
        waiting.remove(&number);
        let Some(mut roof) = roofs.remove(&number) else {
            continue;
        };
        let joins = std::mem::take(&mut roof.joins);
        for join in joins {
            let met = roofs.get(&join.roof);
            let met = met.map(|main| meeting(main, &roof, &join));
            let title = |number: u32| names.get(&number).cloned().unwrap_or_default();
            let ([en, de], [main_en, main_de]) = (title(number), title(join.roof));
            let end = match met {
                Some(Ok(met)) => {
                    if join.end.is_none() {
                        notes.push(Message::new(
                            format!("{en} ends at {main_en} again."),
                            format!("{de} endet wieder an {main_de}."),
                        ));
                    }
                    let cladding = join.before_layers.then(|| cladding(plans, &roof, &met));
                    if let Some(main) = roofs.get_mut(&join.roof) {
                        let cover = Cover {
                            rafters: roof.rules.rafter.height,
                            ..met.cover
                        };
                        main.covered.push(Covered {
                            roof: number,
                            cover,
                        });
                    }
                    Some(Abutment {
                        cladding: cladding.flatten(),
                        ..met.abutment
                    })
                }
                Some(Err(why)) if join.end.is_some() => {
                    notes.push(Message::new(
                        format!(
                            "{en} does not meet {main_en} any more and ends at its own side until it does: {}",
                            why.en
                        ),
                        format!(
                            "{de} trifft nicht mehr auf {main_de} und endet so lange an seiner eigenen Seite: {}",
                            why.de
                        ),
                    ));
                    None
                }
                _ => None,
            };
            roof.joins.push(Join { end, ..join });
        }
        roofs.insert(number, roof);
    }
    for number in waiting {
        let joins = roofs.get_mut(&number).map(|roof| &mut roof.joins);
        for join in joins.into_iter().flatten() {
            join.end = None;
        }
    }
    let done = change_roofs(plans, |plan| {
        if let Some(roof) = roofs.remove(&plan.number) {
            *plan = roof;
        }
        Ok(())
    });
    debug_assert!(done.is_ok(), "nothing in it can fail");
}

/// The timbers of side roofs whose plates end at other layers of the main wall than before, and how long they are.
pub(crate) fn at_other_layers(doc: &Doc, plans: &Plans) -> Vec<(ElementId, f64)> {
    let layers = |join: &Join| {
        let end = join.end.as_ref()?;
        Some(end.cladding.map_or(0.0, |cladding| cladding.thickness))
    };
    let is_other = |own: &&Construction| {
        let now = plans.get(&own.id).map(|plan| &plan.recipe);
        let (Recipe::Roof(was), Some(Recipe::Roof(is))) = (&own.recipe, now) else {
            return false;
        };
        was.joins.iter().any(|join| {
            let mut same = is.joins.iter();
            let same = same.find(|other| (other.roof, other.side) == (join.roof, join.side));
            let both = layers(join).zip(same.and_then(layers));
            both.is_some_and(|(was, is)| (was - is).abs() > NEAR / 10.0)
        })
    };
    let own = doc.constructions.iter().filter(is_other);
    let parts = own.flat_map(|own| own.parts().map(|(_, part)| part));
    parts
        .filter_map(|id| Some((id, drawn_length(&doc.model, id)?)))
        .collect()
}

/// Says which of these timbers have another length now.
pub(crate) fn say_other_lengths(
    before: &[(ElementId, f64)],
    model: &Model,
    notes: &mut Vec<Message>,
) {
    let both = before.iter();
    let both = both.filter_map(|(id, was)| Some((*id, (*was, drawn_length(model, *id)?))));
    let other: Vec<_> = both
        .filter(|(_, (was, is))| (was - is).abs() > NEAR / 10.0)
        .collect();
    say_lengths(model, &other, notes);
}

fn drawn_length(model: &Model, id: ElementId) -> Option<f64> {
    match model.element(id)?.kind {
        Kind::Beam { length, .. } => Some(length),
        _ => None,
    }
}

/// The layers that lie before the main wall as high as the plates of the side roof: these end there.
fn cladding(plans: &Plans, side: &RoofPlan, met: &Meeting) -> Option<Cladding> {
    let house = met.cover.house?;
    let band = plate_band(side)?;
    let found = walls_of(plans).filter_map(|wall| wall_cladding(wall, house, &met.abutment, band));
    found.reduce(|a, b| Cladding {
        thickness: a.thickness.max(b.thickness),
        top: a.top.max(b.top),
    })
}

fn plate_band(side: &RoofPlan) -> Option<(f64, f64)> {
    let thick = side.rules.plate.map_or(0.0, |plate| plate.height);
    let eaves = side.sides.iter().filter(|side| !side.gable);
    let low = eaves.map(|own| side.plate_top(own) - thick);
    Some((low.reduce(f64::min)?, thick))
}

fn wall_cladding(
    wall: &Wall,
    house: [DVec2; 2],
    abutment: &Abutment,
    (low, thick): (f64, f64),
) -> Option<Cladding> {
    let (_, face) = studs(wall);
    let top = wall.base + wall.highest();
    let thickness = wall.thickness() - face;
    let along = direction(wall);
    let [a, b] = house.map(|corner| (corner - wall.start).dot(along));
    let shared = a.max(b).min(wall.length()) - a.min(b).max(0.0);
    let inward = inward(wall);
    let at = wall.start + inward * face - abutment.foot.truncate();
    (inward.dot(abutment.uphill) < -1.0 + 1e-6
        && at.dot(abutment.uphill).abs() < NEAR
        && shared > NEAR
        && wall.base < low + thick
        && top > low + NEAR
        && thickness > 0.0)
        .then_some(Cladding { thickness, top })
}

/// Where a side roof meets a main roof whose other side roofs are known.
fn meeting(main: &RoofPlan, plan: &RoofPlan, join: &Join) -> Result<Meeting, Message> {
    let apart = said(&RoofError::RoofsApart);
    let side = plan.place_of_side(join.side).ok_or(apart)?;
    let main_roof = main.for_side_roofs()?;
    let met = meet(&main_roof, &plan.outline(), side, join.board);
    let met = met.map_err(|error| plan.refusal(error))?;
    let mut others = main.covered.iter();
    if others.any(|other| other.cover.meets(&met.cover)) || main.covered.len() >= MAX_COVERED {
        return Err(Message::new(
            "Another side roof lies in the same place.",
            "An derselben Stelle liegt schon ein anderes Nebendach.",
        ));
    }
    Ok(met)
}

/// Whether a roof ends at another one, by itself or by those between them.
fn leads_to(plans: &Plans, from: u32, to: u32) -> bool {
    let mut seen = BTreeSet::new();
    let mut next = vec![from];
    while let Some(number) = next.pop() {
        if number == to {
            return true;
        }
        if seen.insert(number) {
            let roof = roofs_of(plans).find(|roof| roof.number == number);
            let mains = roof.into_iter().flat_map(|roof| &roof.joins);
            next.extend(mains.map(|join| join.roof));
        }
    }
    false
}

/// A way in which two roofs could meet, or why they do not.
struct Try {
    side_roof: u32,
    join: Join,
    is_gable: bool,
    met: Result<Meeting, RoofError>,
}

/// All ways in which one of the roofs can end at another one.
fn tries(
    plans: &Plans,
    (side_roofs, mains): (&BTreeSet<u32>, &BTreeSet<u32>),
    side: Option<u32>,
    board: impl Fn(&RoofPlan) -> ValleyBoard,
) -> Result<Vec<Try>, CommandError> {
    let mut out = Vec::new();
    for main in roofs_of(plans).filter(|roof| mains.contains(&roof.number)) {
        let main_roof = main.for_side_roofs().map_err(CommandError::Refused)?;
        let others = roofs_of(plans).filter(|roof| side_roofs.contains(&roof.number));
        for plan in others.filter(|plan| plan.number != main.number) {
            let outline = plan.outline();
            let board = board(plan);
            for (place, own) in plan.sides.iter().enumerate() {
                if side.is_some_and(|side| side != own.id) {
                    continue;
                }
                let met = meet(&main_roof, &outline, place, board);
                out.push(Try {
                    side_roof: plan.number,
                    join: Join {
                        roof: main.number,
                        side: own.id,
                        board,
                        end: None,
                        before_layers: false,
                    },
                    is_gable: own.gable,
                    met,
                });
            }
        }
    }
    Ok(out)
}

/// Sets up the same join for the command and for a trial on a copy of the drawing.
fn plan_join(
    plans: &mut Plans,
    own: Option<u32>,
    main: Option<u32>,
    side: Option<u32>,
    chosen: &BTreeSet<u32>,
    board_size: (Option<f64>, Option<f64>),
) -> Result<(u32, u32, u32), CommandError> {
    let all: BTreeSet<u32> = roofs_of(plans).map(|roof| roof.number).collect();
    for number in [own, main].into_iter().flatten() {
        if !all.contains(&number) {
            return Err(unknown_roof(number));
        }
    }
    let (own, main) = (own.map(only), main.map(only));
    let meant = if chosen.is_empty() { &all } else { chosen };
    let given = own.is_some() || main.is_some();
    if !given && meant.len() != 2 {
        return Err(refused(
            "Choose timbers of two roofs, or name both by their numbers.",
            "Wähle Hölzer von zwei Dächern, oder nenne beide mit ihren Nummern.",
        ));
    }
    let meant = if given { &all } else { meant };
    let groups = (
        own.as_ref().unwrap_or(meant),
        main.as_ref().unwrap_or(meant),
    );
    let board = |plan: &RoofPlan| {
        let known = plan.joins.first().map(|join| join.board);
        let known = known.unwrap_or_default();
        ValleyBoard {
            thickness: board_size.0.unwrap_or(known.thickness),
            width: board_size.1.or(known.width),
        }
    };
    let mut tries = tries(plans, groups, side, board)?;
    // The end of a wing is the likely one, and the one that is nearest to the other roof.
    tries.sort_by(|a, b| {
        let far = |of: &Try| of.met.as_ref().map_or(0.0, |met| met.abutment.reach);
        b.is_gable.cmp(&a.is_gable).then(far(a).total_cmp(&far(b)))
    });
    let best = tries.iter().position(|of| of.met.is_ok());
    let Some(best) = best else {
        let why = tries
            .iter()
            .filter_map(|of| Some((of.side_roof, of.met.as_ref().err()?)))
            .min_by_key(|(_, error)| rank(error));
        let why = why.map_or(said(&RoofError::RoofsApart), |(number, error)| {
            let plan = roofs_of(plans).find(|roof| roof.number == number);
            plan.map_or_else(|| said(error), |plan| plan.refusal(error.clone()))
        });
        return Err(CommandError::Refused(why));
    };
    let Try {
        side_roof,
        mut join,
        met,
        ..
    } = tries.swap_remove(best);
    if leads_to(plans, join.roof, side_roof) {
        return Err(refused(
            "The main roof ends at this side roof already.",
            "Das Hauptdach endet schon an diesem Nebendach.",
        ));
    }
    let own = roofs_of(plans).find(|roof| roof.number == side_roof);
    let layers = own.zip(met.as_ref().ok());
    let layers = layers.and_then(|(own, met)| cladding(plans, own, met));
    join.before_layers = layers.is_some();
    join.end = met.ok().map(|met| met.abutment);
    change_roofs(plans, |plan| {
        if plan.number != side_roof {
            return Ok(());
        }
        plan.joins.retain(|other| other.side != join.side);
        if plan.joins.len() >= MAX_ABUTMENTS {
            return Err(refused(
                format!("A roof can end at {MAX_ABUTMENTS} others at most."),
                format!("Ein Dach kann an höchstens {MAX_ABUTMENTS} anderen enden."),
            ));
        }
        plan.joins.push(join.clone());
        Ok(())
    })?;
    Ok((side_roof, join.roof, join.side))
}

/// Tries the suggested command without changing history or starting another session.
pub(crate) fn trial_join(doc: &Doc, wing: u32, main: u32) -> Result<Doc, CommandError> {
    let mut trial = doc.clone();
    trial.know_named();
    let mut plans = trial.constructions.plans();
    plan_join(
        &mut plans,
        Some(wing),
        Some(main),
        None,
        &BTreeSet::new(),
        (None, None),
    )?;
    let mut notes = Vec::new();
    rework(&mut trial, Change::to(plans), &mut notes)?;
    crate::braces::go_along(&mut trial, &doc.model, &mut notes)?;
    crate::needless::go(doc, &mut trial, &mut notes)?;
    trial.pieces_let_go(doc);
    trial.prune();
    trial.keep_fixings(doc, &mut notes)?;
    crate::commands::finish_model_change(doc, &mut trial, &mut notes)?;
    Ok(trial)
}

impl Session {
    pub(crate) fn roof_join(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let number = |name: &str| {
            let number = args.count(name);
            number.map(|number| u32::try_from(number).unwrap_or(u32::MAX))
        };
        let (own, main, side) = (number("roof"), number("main"), number("side"));
        let chosen = self.roofs_of_elements(args);
        if args.flag("remove") == Some(true) {
            return self.part_roofs(own, main, side, &chosen);
        }
        let title = Message::new("Join roofs", "Dächer verschneiden");
        let mut ends = Vec::new();
        let mut joined = None;
        let board = (args.number("thickness"), args.number("width"));
        let mut outcome = self.edit_plans(title, |plans| {
            let (side_roof, main, side) = plan_join(plans, own, main, side, &chosen, board)?;
            ends = at_corners(plans, side_roof, main);
            joined = Some((side_roof, main, side));
            Ok(Value::Null)
        })?;
        if let Some((own, main, side)) = joined {
            let constructions = &self.history.state().constructions;
            let plans = constructions.plans();
            let own: Vec<&RoofPlan> = roofs_of(&plans).filter(|roof| roof.number == own).collect();
            let mut value = answer(&own, Some(self), |_, _, _| {})?;
            if let Some(value) = value.as_object_mut() {
                value.insert("main".to_owned(), json!(main));
                value.insert("side".to_owned(), json!(side));
            }
            outcome.value = value;
        }
        outcome.notes.extend(self.running_in(&ends));
        Ok(outcome)
    }

    /// Notes on those of the walls whose solids lie in the walls of the house. Without any it costs nothing.
    fn running_in(&self, ends: &[AtCorner]) -> Vec<Message> {
        if ends.is_empty() {
            return Vec::new();
        }
        let doc = self.history.state();
        let walls = doc
            .constructions
            .iter()
            .filter_map(|own| match &own.recipe {
                Recipe::Walls(_) => Some(own.parts()),
                _ => None,
            });
        let owners: BTreeMap<ElementId, u32> =
            walls.flatten().map(|(wall, part)| (part, wall)).collect();
        let gathered = self.with_engine(|engine| {
            engine.wait_for_parts();
            let plan = engine.plan().cloned()?;
            let parts = plan.parts.iter().filter_map(|planned| {
                let wall = owners.get(&planned.id)?;
                let element = doc.model.element(planned.id)?;
                let done = engine.evaluated(&planned.key)?;
                Some((*wall, element.frame, Arc::clone(done)))
            });
            Some((parts.collect::<Vec<_>>(), Arc::clone(engine.geometry())))
        });
        let Some((parts, geometry)) = gathered.flatten() else {
            return ends.iter().map(AtCorner::say).collect();
        };
        let meant = ends
            .iter()
            .filter(|end| end.runs_in(&parts, geometry.as_ref()));
        meant.map(AtCorner::say).collect()
    }

    /// The roofs that the elements of a command belong to.
    fn roofs_of_elements(&self, args: &Args) -> BTreeSet<u32> {
        let constructions = &self.history.state().constructions;
        let owners = constructions.owners();
        let roofs = roofs_by_id(&constructions.plans());
        let elements = args.elements("elements").unwrap_or_default().iter();
        let owners = elements.filter_map(|element| owners.get(element));
        let roofs = owners.filter_map(|(construction, _)| roofs.get(construction).copied());
        roofs.collect()
    }

    fn part_roofs(
        &mut self,
        own: Option<u32>,
        main: Option<u32>,
        side: Option<u32>,
        chosen: &BTreeSet<u32>,
    ) -> Result<Outcome, CommandError> {
        let title = Message::new("Part roofs", "Dächer trennen");
        self.edit_plans(title, |plans| {
            let is_meant = |number: u32, join: &Join| {
                let named = own.is_some() || main.is_some();
                own.is_none_or(|own| own == number)
                    && main.is_none_or(|main| main == join.roof)
                    && side.is_none_or(|side| side == join.side)
                    && (named || chosen.contains(&number) || chosen.contains(&join.roof))
            };
            let joins = roofs_of(plans).flat_map(|roof| {
                let number = roof.number;
                roof.joins.iter().map(move |join| (number, join))
            });
            let joins: Vec<(u32, &Join)> = joins.collect();
            // With one there is no doubt.
            let is_only = joins.len() == 1 && chosen.is_empty();
            let meant = joins.iter().filter(|(number, join)| {
                let is_free = is_only && own.is_none() && main.is_none() && side.is_none();
                is_free || is_meant(*number, join)
            });
            let meant: BTreeSet<(u32, u32)> = meant.map(|(n, join)| (*n, join.side)).collect();
            if meant.is_empty() {
                return Err(bad(
                    "roof",
                    "no roof that is meant ends at another one",
                    "Keines der gemeinten Dächer endet an einem anderen",
                ));
            }
            change_roofs(plans, |plan| {
                let number = plan.number;
                plan.joins
                    .retain(|join| !meant.contains(&(number, join.side)));
                Ok(())
            })?;
            let roofs: BTreeSet<u32> = meant.iter().map(|(number, _)| *number).collect();
            Ok(json!({ "roofs": roofs }))
        })
    }
}

fn only(number: u32) -> BTreeSet<u32> {
    BTreeSet::from([number])
}

fn roofs_by_id(plans: &Plans) -> BTreeMap<u64, u32> {
    let numbers = plans.iter().filter_map(|(id, plan)| match &plan.recipe {
        crate::recipe::Recipe::Roof(roof) => Some((*id, roof.number)),
        _ => None,
    });
    numbers.collect()
}

/// Adds the constructions of the roofs that some of them end at, or that end at them: what one of two takes
/// from the other would come back without it.
pub(crate) fn joined_roofs(plans: &Plans, meant: &mut BTreeSet<u64>) {
    let numbers = roofs_by_id(plans);
    let pairs = roofs_of(plans).flat_map(|roof| {
        let mains = roof.joins.iter().filter(|join| join.end.is_some());
        mains.map(|join| [roof.number, join.roof])
    });
    let pairs: Vec<[u32; 2]> = pairs.collect();
    loop {
        let known = meant.len();
        for pair in &pairs {
            let ids = numbers.iter().filter(|(_, number)| pair.contains(number));
            let ids: Vec<u64> = ids.map(|(id, _)| *id).collect();
            if ids.iter().any(|id| meant.contains(id)) {
                meant.extend(ids);
            }
        }
        if meant.len() == known {
            return;
        }
    }
}
