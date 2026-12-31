//! Combinations not yet built against a measured plane. The same rules
//! apply after following neighbours, on file diagnostics and to read-only work.
use crate::elements::PieceOf;
use crate::floor_plan::{FloorPlan, Surface};
use crate::lifting_points::Piece;
use crate::recipe::{Plans, Recipe};
use crate::wall_outline::inside;
use crate::wall_plan::UnderFloor::{Automatic, Manual};
use frato_command::Message;
use frato_geom::DVec2;

fn problem(f: &FloorPlan, en: &str, de: &str) -> Message {
    let n = f.number;
    Message::new(
        format!("Floor {n} is out of level. {en}"),
        format!("Decke {n} liegt nicht waagerecht. {de}"),
    )
}

/// Do not turn a measured floor into loose timbers as a side effect of a tilt.
pub(crate) fn unplaced(recipe: &Recipe) -> Option<Message> {
    match recipe {
        Recipe::Floor(f) if f.slope.is_some() => Some(problem(
            f,
            "Change the slope with heights or measured points instead.",
            "Ändere das Gefälle mit Eckhöhen oder Messpunkten.",
        )),
        _ => None,
    }
}

pub(crate) fn alone(f: &FloorPlan) -> Option<Message> {
    f.slope?;
    if f.division.is_wanted() {
        return Some(problem(
            f,
            "It cannot be divided into elements yet.",
            "Sie kann noch nicht in Elemente geteilt werden.",
        ));
    }
    if !f.girders.is_empty() || !f.openings.is_empty() {
        return Some(problem(
            f,
            "Girders and openings still need a level floor.",
            "Unterzüge und Öffnungen brauchen noch eine waagerechte Decke.",
        ));
    }
    (!f.lifts.is_empty()).then(|| crane(f.number, true))
}

pub(crate) fn loaded(doc: &crate::doc::Doc) -> Option<Message> {
    if doc.loads.is_empty() {
        return None;
    }
    let pieces = doc
        .constructions
        .iter()
        .flat_map(|home| home.elements.iter().map(move |part| (home, part)));
    pieces
        .filter(|(_, piece)| doc.loads.known.contains_key(&piece.key))
        .find_map(lifting)
}

fn crane(n: u32, is_weighed: bool) -> Message {
    let (en, de) = if is_weighed {
        ("is in the lists", "steht in den Listen")
    } else {
        ("is not known", "ist nicht bekannt")
    };
    Message::new(
        format!(
            "Floor {n} is out of level. It cannot be hung from the crane or loaded yet; its weight {en}."
        ),
        format!(
            "Decke {n} liegt nicht waagerecht. Sie kann noch nicht an den Kran gehängt oder verladen werden. Ihr Gewicht {de}."
        ),
    )
}

pub(crate) fn lifting(piece: Piece<'_>) -> Option<Message> {
    loading(piece, true)
}

/// Why it can be neither lifted nor loaded, for a piece whose weight is known or not.
pub(crate) fn loading((home, piece): Piece<'_>, is_weighed: bool) -> Option<Message> {
    match (&home.recipe, piece.of) {
        (Recipe::Floor(f), _) if f.slope.is_some() => Some(crane(f.number, is_weighed)),
        (Recipe::Walls(plan), PieceOf::Wall(id))
            if plan.wall(id).is_some_and(|w| !w.cross.is_empty()) =>
        {
            Some(Message::new(
                format!("Wall {id} meets a sloping floor. It cannot be lifted or loaded yet."),
                format!(
                    "Wand {id} liegt an einer schiefen Decke. Sie kann noch nicht an den Kran oder auf den Lkw."
                ),
            ))
        }
        _ => None,
    }
}

fn against(f: &FloorPlan, other: &Recipe, (bottom, top): (f64, f64)) -> Option<Message> {
    let near = |z: f64| z >= bottom - 50.0 && z <= top + 50.0;
    let over = |at: DVec2| inside(&f.corners, at);
    match other {
        Recipe::Walls(plan) => {
            for w in &plan.set.walls {
                if w.cross.is_empty() || !crate::stacking::meets(f, w) {
                    continue;
                }
                let id = w.id.0;
                let below = plan.under_floor.iter().any(
                    |(Automatic(wall, floor) | Manual { wall, floor })| {
                        *wall == id && *floor == f.number
                    },
                );
                if !below && (!near(w.base) || w.cross.foot.is_none()) {
                    continue;
                }
                let divided = !w.joints.is_empty()
                    || w.joint_rules()
                        .is_some_and(|r| r.longest > 0.0 || r.heaviest > 0.0);
                let raised = plan
                    .lifts
                    .iter()
                    .any(|l| plan.wall_of(&l.element) == Some(id));
                let detail = !w.notches.is_empty()
                    || w.storey_lap.lap != 0.0
                    || w.details.foot_batten.is_some();
                if divided || raised || detail {
                    return Some(problem(
                        f,
                        &format!(
                            "Wall {id} needs a plain bearing. Remove division, lifting points, lap, notched skirt or foot batten first."
                        ),
                        &format!(
                            "Wand {id} braucht ein einfaches Auflager. Nimm zuerst Teilung, Anschlagpunkte, Übergriff, ausgeschnittene Schürze oder Anschlagholz weg."
                        ),
                    ));
                }
                if below && w.head_rules().pieces == 0 || !below && w.foot_rules().pieces == 0 {
                    return Some(problem(
                        f,
                        "Keep a plate against the floor.",
                        "An der Decke muss eine Schwelle oder ein Rähm bleiben.",
                    ));
                }
                if w.cross.foot.is_some()
                    && (w.gable_apart
                        || plan
                            .set
                            .openings
                            .iter()
                            .any(|o| o.wall == w.id && o.sill <= 0.0))
                {
                    return Some(problem(
                        f,
                        "A level gable plate or door at the sloping foot is not supported yet.",
                        "Eine waagerechte Giebelplatte oder Tür am schiefen Fuß geht noch nicht.",
                    ));
                }
            }
        }
        Recipe::Railing(r) if near(r.edge.bottom) && r.edge.line.iter().copied().any(over) => {
            return Some(problem(
                f,
                "A railing cannot stand here yet.",
                "Hier kann noch kein Geländer stehen.",
            ));
        }
        Recipe::Stair(stair)
            if (near(stair.top()) && over(stair.end()))
                || (near(stair.bottom) && over(stair.start)) =>
        {
            return Some(problem(
                f,
                "The stair still needs a level landing.",
                "Die Treppe braucht noch einen waagerechten Antritt und Austritt.",
            ));
        }
        Recipe::Timberwall(w) if near(w.base) && w.points.iter().copied().any(over) => {
            return Some(problem(
                f,
                "A timber-framed wall needs a level sill.",
                "Eine Fachwerkwand braucht eine waagerechte Schwelle.",
            ));
        }
        Recipe::Timberwall(w) if near(w.base + w.height) && w.points.iter().copied().any(over) => {
            return Some(problem(
                f,
                "A timber-framed wall has one height. Give it with height.",
                "Eine Fachwerkwand hat eine Höhe. Gib sie mit Höhe an.",
            ));
        }
        Recipe::Canopy(c) if c.wall.is_some_and(|id| f.walls.iter().any(|w| w.id == id)) => {
            return Some(problem(
                f,
                "Draw a free-standing canopy here.",
                "Zeichne das Vordach hier freistehend.",
            ));
        }
        Recipe::Roof(roof)
            if crate::stacking::eaves(roof).any(|foot| {
                near(foot.base) && crate::lifting::overlap(&foot.ring(), &f.corners)
            }) =>
        {
            return Some(problem(
                f,
                "A roof plate still needs a level bearing.",
                "Die Fußpfette braucht noch ein waagerechtes Auflager.",
            ));
        }
        _ => {}
    }
    None
}

/// An existing combination in a file is reported but must not prevent
/// changes to unrelated constructions, or its own removal.
pub(crate) fn conflict(plans: &Plans, before: &[&Recipe]) -> Option<Message> {
    for own in plans.values() {
        let Recipe::Floor(f) = &own.recipe else {
            continue;
        };
        if f.slope.is_none() {
            continue;
        }
        let changed = !before.contains(&&own.recipe);
        if changed && let Some(message) = alone(f) {
            return Some(message);
        }
        let [bottom, _] = f.heights(Surface::Bottom);
        let [_, top] = f.heights(Surface::Top);
        for other in plans.values() {
            if let Some(message) = against(f, &other.recipe, (bottom, top))
                && (changed || !before.contains(&&other.recipe))
            {
                return Some(message);
            }
        }
    }
    None
}
