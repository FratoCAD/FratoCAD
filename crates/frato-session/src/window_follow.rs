//! Windows go with their openings, and the layers of the walls end around them. After every change of a
//! construction each window looks for its opening: it takes its place, its size and the layers of the wall, or goes if
//! the opening was deleted. Who moves a window by itself moves its opening. Windows between drawn timbers follow the
//! fields that these make, see `window_fields.rs`. Specification: `docs/specs/window.md`, section 5.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, number};
use frato_wall::{Opening, OpeningId, Reach, Side, Wall};
use frato_window::{Gaps, Host, USUAL_GAPS};

use crate::elements::{SHIPPED, TO_DIVIDE_WITH};
use crate::opening_numbers::next_opening;
use crate::recipe::{Planned, Plans, Recipe};
use crate::wall_plan::{WallPlan, direction, inward};
use crate::walls::{plans_mut, plans_of};
use crate::window_fields::{Places, at_opening, places_in, places_of, share_out};
use crate::window_plan::{Hold, Spot, WindowPlan, host_of, kind_of};

/// A window that was put aside from its wall by less than this stands in it, in mm.
const IN_WALL: f64 = 1.0;

fn window_in(recipe: &Recipe) -> Option<&WindowPlan> {
    match recipe {
        Recipe::Window(window) => Some(window),
        _ => None,
    }
}

/// An opening with its wall.
pub(crate) fn opening_in(plans: &Plans, id: u32) -> Option<(&Wall, &Opening)> {
    plans_of(plans).find_map(|(_, plan)| {
        let opening = plan.set.openings.iter().find(|o| o.id.0 == id)?;
        Some((plan.wall(opening.wall.0)?, opening))
    })
}

fn opening_mut(plans: &mut Plans, id: u32) -> Option<&mut Opening> {
    plans_mut(plans).find_map(|plan| plan.set.openings.iter_mut().find(|o| o.id.0 == id))
}

/// Brings all windows in line with their openings. `before` are the recipes as they were.
pub(crate) fn follow(
    plans: &mut Plans,
    before: &[&Recipe],
    notes: &mut Vec<Message>,
) -> Result<(), Message> {
    let windows = || before.iter().filter_map(|recipe| window_in(recipe));
    let had = windows().filter_map(|window| Some((window.opening?, window.field)));
    let had: BTreeSet<(u32, u32)> = had.collect();
    let is_window = |plan: &Planned| window_in(&plan.recipe).is_some();
    let is_cut = |own: &Opening| {
        !(own.reaches.is_empty() && own.further.is_empty() && own.filled.is_empty())
    };
    let is_cut = |plan: &WallPlan| plan.set.openings.iter().any(is_cut);
    if had.is_empty()
        && !plans.values().any(is_window)
        && !plans_of(plans).any(|(_, plan)| is_cut(plan))
    {
        return Ok(());
    }
    // The openings and the windows as they were.
    let mut known: BTreeMap<u32, Places> = BTreeMap::new();
    for recipe in before {
        if let Recipe::Walls(plan) = recipe {
            let all = plan.set.openings.iter();
            known.extend(all.filter_map(|own| Some((own.id.0, places_in(plan, own)?))));
        }
    }
    let was: BTreeMap<u32, &WindowPlan> = windows().map(|own| (own.number, own)).collect();
    let layouts = share_out(plans, &known, &was, notes)?;
    let ids = plans.iter().filter(|(_, plan)| is_window(plan));
    let ids: Vec<u64> = ids.map(|(id, _)| *id).collect();
    let mut ends: BTreeMap<(u32, u32), (Vec<Reach>, f64)> = BTreeMap::new();
    for id in ids {
        let Some(planned) = plans.get(&id) else {
            continue;
        };
        let Some(mut window) = window_in(&planned.recipe).cloned() else {
            continue;
        };
        let Some(opening) = window.opening else {
            continue;
        };
        if ends.contains_key(&(opening, window.field)) {
            // A copy of the window in this opening gets one of its own. That would be divided like this one if drawn
            // timbers stand here, so the copy of a window between them stands by itself.
            let is_shared = places_of(plans, opening).is_some_and(|places| places.is_shared);
            if is_shared {
                notes.push(without_opening(&window));
                window.opening = None;
            } else {
                window.opening = own_opening(plans, &window);
            }
            window.field = 0;
        } else if opening_in(plans, opening).is_none() {
            if known.contains_key(&opening) {
                notes.push(gone(&window));
                plans.remove(&id);
                continue;
            }
            // Its wall is no wall any more.
            window.opening = None;
        }
        if let Some(opening) = window.opening {
            let was = was.get(&window.number).copied();
            let reaches = in_step(plans, &mut window, was, notes)?;
            // By the materials that ship, as everything that a wall is taken apart by.
            let weight = window.weigh(&SHIPPED, Some(TO_DIVIDE_WITH));
            let weight: f64 = weight.masses.iter().map(|(mass, _)| mass).sum();
            let weight = (weight * 10.0).round() / 10.0;
            ends.insert((opening, window.field), (reaches, weight));
        }
        if let Some(planned) = plans.get_mut(&id) {
            planned.name = window.title(window.language);
            planned.recipe = Recipe::Window(Box::new(window));
        }
    }
    for opening in plans_mut(plans).flat_map(|plan| &mut plan.set.openings) {
        let id = opening.id.0;
        let old = std::iter::once(std::mem::take(&mut opening.reaches));
        let old = old.chain(std::mem::take(&mut opening.further));
        let old = old.chain(std::iter::repeat(Vec::new()));
        let weights = std::mem::take(&mut opening.filled).into_iter();
        let old = old.zip(weights.chain(std::iter::repeat(0.0)));
        let layout = layouts.get(&id);
        // What remains of a window that became plain parts keeps its room and its weight.
        if let (Some(layout), Some(before)) = (layout, known.get(&id)) {
            for (from, old) in (0..).zip(old.take(before.all.len())) {
                if let (Some(to), false) = (layout.now.get(&from), had.contains(&(id, from))) {
                    ends.entry((id, *to)).or_insert(old);
                }
            }
        }
        let count = layout.map_or(1, |layout| layout.places.all.len());
        let new = (0..).zip(0..count);
        let new = new.map(|(field, _)| ends.remove(&(id, field)).unwrap_or_default());
        let (reaches, weights): (Vec<_>, Vec<f64>) = new.unzip();
        let mut reaches = reaches.into_iter();
        opening.reaches = reaches.next().unwrap_or_default();
        opening.further = reaches.collect();
        while opening.further.last().is_some_and(Vec::is_empty) {
            opening.further.pop();
        }
        opening.filled = weights;
        while opening.filled.last().is_some_and(|weight| *weight <= 0.0) {
            opening.filled.pop();
        }
    }
    Ok(())
}

/// The window takes the place and the size of its opening, or the opening goes with the window. The answer is where
/// the layers of the wall end.
fn in_step(
    plans: &mut Plans,
    window: &mut WindowPlan,
    was: Option<&WindowPlan>,
    notes: &mut Vec<Message>,
) -> Result<Vec<Reach>, Message> {
    let number = window.opening.unwrap_or_default();
    let Some(places) = places_of(plans, number) else {
        return Ok(Vec::new());
    };
    if let Some(reason) = places.refusal() {
        return Err(at_opening(number, &reason));
    }
    let Some(mut opening) = places.of(window).cloned() else {
        return Ok(Vec::new());
    };
    let is_shared = places.is_shared;
    let is_beside_leaf = places.is_beside_leaf(&opening);
    let wall = places.wall;
    window.storey.clone_from(&wall.storey);
    let here = Spot::of(&wall, &opening);
    let is_moved = !window.spot.is_like(&here) && was.is_some_and(|was| was.spot.is_like(&here));
    if is_moved && is_shared {
        let title = |language| window.title(language);
        notes.push(Message::new(
            format!(
                "{} stays between the timbers of opening {number}. Move the opening instead.",
                title(Language::English)
            ),
            format!(
                "{} bleibt zwischen den Hölzern der Öffnung {number}. Verschiebe stattdessen die Öffnung.",
                title(Language::German)
            ),
        ));
    } else if is_moved {
        // Somebody moved the window and not the wall.
        let by = window.spot.corner - here.corner;
        let is_beside = by.truncate().dot(here.out).abs() > IN_WALL
            || window.spot.out.distance(here.out) > 1e-6;
        if is_beside {
            let title = |language| window.title(language);
            notes.push(Message::new(
                format!("{} stays in its wall.", title(Language::English)),
                format!("{} bleibt in seiner Wand.", title(Language::German)),
            ));
        }
        opening.position += by.truncate().dot(direction(&wall));
        opening.sill += by.z;
        if let Some(own) = opening_mut(plans, number) {
            own.clone_from(&opening);
        }
    }
    window.spot = Spot::of(&wall, &opening);
    let (host, kind) = (host_of(&wall, &opening), kind_of(&opening));
    let is_released = is_shared && window.hold == Hold::Frame;
    if is_released {
        notes.push(released(window));
        window.hold = Hold::Opening;
    }
    let is_refit = is_shared && was.is_some_and(|was| was.rules != window.rules);
    if is_released || is_refit || window.host != host || window.unit.kind != kind {
        window.unit.kind = kind;
        let adapted = adapt(window, host, notes);
        adapted.map_err(|error| {
            // The wall has the opening as a whole, not the field.
            let whole = opening_in(plans, number).map(|(_, whole)| whole.clone());
            let of_wall = whole.and_then(|whole| wall_against(plans, whole));
            of_wall.unwrap_or_else(|| {
                if is_shared {
                    of_field(number, &error)
                } else {
                    error
                }
            })
        })?;
    }
    let ends = window.output()?.ends;
    let reaches = ends.iter().map(|end| {
        let (start, end_at) = match wall.side {
            Side::Left => (end.left, end.right),
            Side::Right => (end.right, end.left),
        };
        Reach {
            start,
            end: end_at,
            // There is no plate below that a layer could end on.
            bottom: if is_beside_leaf { 0.0 } else { end.bottom },
            top: end.top,
        }
    });
    Ok(reaches.collect())
}

/// Why a window does not go into its field. What it calls the opening is that field.
fn of_field(opening: u32, reason: &Message) -> Message {
    Message::new(
        format!(
            "Opening {opening}, field between the timbers: {}",
            reason.en
        ),
        format!(
            "Öffnung {opening}, Feld zwischen den Hölzern: {}",
            reason.de
        ),
    )
}

/// What the wall says against an opening of this place and size. Where the wall ends, no other window helps, so its
/// answer comes before that of the window.
pub(crate) fn wall_against(plans: &Plans, opening: Opening) -> Option<Message> {
    let home = plans_of(plans).find(|(_, plan)| plan.wall(opening.wall.0).is_some());
    let mut home = home?.1.clone();
    home.set.openings.retain(|own| own.id != opening.id);
    home.set.openings.push(opening);
    home.build().err()
}

/// Lets the window fill another opening or another wall.
fn adapt(window: &mut WindowPlan, host: Host, notes: &mut Vec<Message>) -> Result<(), Message> {
    match window.hold {
        Hold::Opening => {
            let size = frato_window::frame_for(&window.unit, &window.rules, &host);
            let [width, height] = size.map_err(|error| window.refusal(&error))?;
            (window.unit.width, window.unit.height) = (width, height);
        }
        Hold::Frame => {
            let gaps = frato_window::gaps_for(&window.unit, &window.rules, &host);
            let gaps = gaps.map_err(|error| window.refusal(&error))?;
            let is_other = |was: f64, is: f64| (was - is).abs() > 0.05;
            let old = window.rules.gaps;
            if is_other(old.sides, gaps.sides) || is_other(old.top, gaps.top) {
                notes.push(other_gaps(window, &gaps));
            }
            window.rules.gaps = gaps;
        }
    }
    window.host = host;
    Ok(())
}

fn without_opening(window: &WindowPlan) -> Message {
    let title = |language| window.title(language);
    Message::new(
        format!(
            "{} is a copy of a window between timbers and has no opening of its own.",
            title(Language::English)
        ),
        format!(
            "{} ist die Kopie eines Fensters zwischen Hölzern und hat keine eigene Öffnung.",
            title(Language::German)
        ),
    )
}

/// Says that a frame does not keep its size between drawn timbers.
fn released(window: &WindowPlan) -> Message {
    let [en, de] = [Language::English, Language::German].map(|language| {
        let sizes = [window.unit.width, window.unit.height].map(|size| {
            let digits = usize::from((size - size.round()).abs() >= 0.05);
            number(size, digits, language)
        });
        (window.title(language), sizes)
    });
    let ((title, [width, height]), (german, [breadth, tall])) = (en, de);
    Message::new(
        format!(
            "{title} goes by its field between the timbers now and no longer by its frame of {width} × {height}."
        ),
        format!(
            "{german} richtet sich jetzt nach seinem Feld zwischen den Hölzern und nicht mehr nach seinem Rahmen {breadth} × {tall}."
        ),
    )
}

fn gone(window: &WindowPlan) -> Message {
    let title = |language| window.title(language);
    Message::new(
        format!(
            "With its opening, {} is gone too.",
            title(Language::English)
        ),
        format!(
            "Mit der Öffnung ist auch {} gelöscht.",
            title(Language::German)
        ),
    )
}

/// Says that an ordered frame stands in another opening now.
fn other_gaps(window: &WindowPlan, gaps: &Gaps) -> Message {
    let is_usual = USUAL_GAPS.contains(&gaps.sides);
    let [en, de] = [Language::English, Language::German].map(|language| {
        let write = |value: f64| {
            let digits = usize::from((value - value.round()).abs() >= 0.05);
            number(value, digits, language)
        };
        (
            window.title(language),
            [window.unit.width, window.unit.height, gaps.sides, gaps.top].map(write),
            [USUAL_GAPS.start(), USUAL_GAPS.end()].map(|value| write(*value)),
        )
    });
    let (title, [width, height, sides, top], [least, most]) = en;
    let mut english = format!(
        "{title} keeps its frame of {width} × {height}; the gap is {sides} at the sides and {top} at the top now."
    );
    if !is_usual {
        english.push_str(&format!(" Usual at the sides are {least} to {most}."));
    }
    let (title, [width, height, sides, top], [least, most]) = de;
    let mut german = format!(
        "{title} behält seinen Rahmen {width} × {height}; die Fuge ist jetzt seitlich {sides} und oben {top}."
    );
    if !is_usual {
        german.push_str(&format!(" Üblich sind seitlich {least} bis {most}."));
    }
    Message::new(english, german)
}

/// Says that the gaps at the sides are smaller or larger than those one builds.
pub(crate) fn unusual_gap(window: &WindowPlan) -> Option<Message> {
    let sides = window.rules.gaps.sides;
    if USUAL_GAPS.contains(&sides) {
        return None;
    }
    let [en, de] = [Language::English, Language::German].map(|language| {
        let digits = usize::from((sides - sides.round()).abs() >= 0.05);
        (window.title(language), number(sides, digits, language))
    });
    let [least, most] = [USUAL_GAPS.start(), USUAL_GAPS.end()];
    Some(Message::new(
        format!(
            "{}: the gap at the sides is {}. Usual are {least} to {most}.",
            en.0, en.1
        ),
        format!(
            "{}: Die Fuge ist seitlich {}. Üblich sind {least} bis {most}.",
            de.0, de.1
        ),
    ))
}

/// Makes an opening for a copy of a window, in the wall in which it stands; none if it stands in none.
fn own_opening(plans: &mut Plans, window: &WindowPlan) -> Option<u32> {
    let all = || plans_of(plans).flat_map(|(_, plan)| &plan.set.openings);
    let model = all().find(|own| Some(own.id.0) == window.opening)?.clone();
    let is_free = all().all(|own| own.id.0 != window.number);
    let next = if is_free && window.number > 0 {
        window.number
    } else {
        next_opening(plans)
    };
    let (spot, width) = (&window.spot, window.host.width);
    for plan in plans_mut(plans) {
        let found = plan.set.walls.iter().find_map(|wall| {
            let away = spot.corner.truncate() - wall.start;
            let along = away.dot(direction(wall));
            let position = match wall.side {
                Side::Left => along,
                Side::Right => along - width,
            };
            let sill = spot.corner.z - wall.base;
            let is_in = inward(wall).distance(spot.out) < 1e-6
                && away.dot(inward(wall)).abs() < IN_WALL
                && position >= 0.0
                && position + width <= wall.length()
                && sill >= 0.0
                && sill + window.host.height <= wall.highest();
            is_in.then_some((wall.id, position, sill))
        });
        if let Some((wall, position, sill)) = found {
            plan.set.openings.push(Opening {
                id: OpeningId(next),
                wall,
                position,
                sill,
                width,
                height: window.host.height,
                ..model
            });
            return Some(next);
        }
    }
    None
}
