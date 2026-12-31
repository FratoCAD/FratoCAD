//! The commands for windows and house doors in walls. A window fills an opening of a wall and stays a window: these
//! commands change its values, and `constructions.rs` lets its parts and the layers of the wall follow. They begin with
//! `windows.`, because `window.` stands for the window of the program. Specification: `docs/specs/window.md`,
//! section 4.

use std::collections::BTreeSet;

use frato_command::{CommandError, Language, Message, Outcome, plural};
use frato_materials::Materials;
use frato_wall::{Opening, OpeningId, OpeningKind, Wall, WallId};
use frato_window::{
    Board, BoxPlace, Hand, Installation, Kind, Opens, Place, Shutter, SillEnds, SupportKind, Unit,
    Wanted, WindowError,
};
use serde_json::{Value, json};

use crate::commands::{not_available, nothing_selected};
use crate::constructions::named;
use crate::detail_groups::DetailGroups;
use crate::modules::Module;
use crate::naming;
use crate::onward::Line;
use crate::opening_numbers::{next_opening, window_number};
use crate::params::{Args, bad};
use crate::recipe::{Planned, Plans, Recipe, settled};
use crate::roof_plan::capital;
use crate::roofs::material;
use crate::session::Session;
use crate::specs::t;
use crate::taking_out::material_names;
use crate::walls::{
    name, near_edge, of_opening, place, plans_mut, plans_of, unknown_wall, walls_of, within_wall,
};
use crate::window_details::rules_for;
use crate::window_fields::{fill, free, places_of};
use crate::window_follow::{opening_in, unusual_gap, wall_against};
use crate::window_list::has_roof_windows;
use crate::window_order::{Order, UsualWindow, set_bars, word};
use crate::window_plan::{Hold, Spot, WOOD, WindowPlan, host_of, kind_of};
use crate::window_specs::SPECS;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "windows.create" => session.windows_create(args),
        "windows.edit" => session.windows_edit(args),
        "windows.fit" => session.windows_fit(args),
        "windows.outside" => session.windows_outside(args),
        "windows.inside" => session.windows_inside(args),
        "windows.delete" => session.windows_delete(args),
        "list.windows" => session.list_windows(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| {
        let all = &session.history.state().constructions;
        if id == "windows.create" {
            let has_walls =
                |own: &Recipe| matches!(own, Recipe::Walls(plan) if !plan.set.walls.is_empty());
            if all.count(has_walls) > 0 {
                return Ok(());
            }
            return Err(not_available(
                "There are no walls yet.",
                "Es gibt noch keine Wände.",
            ));
        }
        let count = all.count(|own| matches!(own, Recipe::Window(_)));
        let is_listed = id == "list.windows" && all.count(has_roof_windows) > 0;
        if count == 0 && !is_listed {
            return Err(not_available(
                "There is no window yet.",
                "Es gibt noch kein Fenster.",
            ));
        }
        let of_selection = id == "windows.delete" || count > 1 && id != "list.windows";
        if of_selection && selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        Ok(())
    },
};

/// The windows among the constructions.
pub(crate) fn windows_of(plans: &Plans) -> impl Iterator<Item = &WindowPlan> {
    plans.values().filter_map(|plan| match &plan.recipe {
        Recipe::Window(window) => Some(window.as_ref()),
        _ => None,
    })
}

fn unknown_window(number: u32) -> CommandError {
    bad(
        "windows",
        format!("there is no window {number}"),
        format!("Es gibt kein Fenster {number}"),
    )
}

/// The numbers that there are, and whether the one that was typed is that of an opening with another window.
fn known_windows(plans: &Plans, number: u32) -> CommandError {
    let title = |language| {
        let own = windows_of(plans).find(|own| own.opening == Some(number));
        own.map(|own| (own.title(language), own.number))
    };
    let all: BTreeSet<u32> = windows_of(plans).map(|own| own.number).collect();
    let shown: Vec<String> = all.iter().take(MOST_SHOWN).map(u32::to_string).collect();
    let more = if all.len() > MOST_SHOWN { " …" } else { "" };
    let shown = shown.join(", ") + more;
    let (mut en, mut de) = (
        format!("there is no window {number}, only: {shown}"),
        format!("Es gibt kein Fenster {number}, nur: {shown}"),
    );
    if let Some(((name, own), (name_de, _))) = title(Language::English).zip(title(Language::German))
    {
        en += &format!(". In opening {number} stands {name}: `windows={own}`");
        de += &format!(". In der Öffnung {number} steht {name_de}: „fenster={own}“");
    }
    bad("windows", en, de)
}

/// How many numbers a refusal lists.
const MOST_SHOWN: usize = 20;

/// Lets `change` work on every window and brings the name of the construction in line.
fn change_windows(
    plans: &mut Plans,
    mut change: impl FnMut(&mut WindowPlan) -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    for planned in plans.values_mut() {
        if let Recipe::Window(window) = &mut planned.recipe {
            change(window)?;
            planned.name = window.title(window.language);
        }
    }
    Ok(())
}

/// The language of the names in all windows, set if one is given; without a window that of the walls.
fn language(plans: &mut Plans, args: &Args) -> Result<Language, CommandError> {
    let wanted = args.language();
    if let Some(wanted) = wanted {
        change_windows(plans, |window| {
            window.language = wanted;
            Ok(())
        })?;
    }
    let present = windows_of(plans).next().map(|window| window.language);
    let language = wanted.or(present).or_else(|| naming::present(plans));
    Ok(language.unwrap_or_default())
}

/// What stands on an order besides the size.
fn set_unit(window: &mut WindowPlan, args: &Args) -> Result<(), CommandError> {
    let unit = &mut window.unit;
    let had_flat = unit.threshold.is_none() && unit.built_threshold().is_some();
    if let Some(depth) = args.number("depth") {
        unit.depth = depth;
    }
    if let Some(leaves) = args.count("leaves") {
        unit.leaves = u8::try_from(leaves).unwrap_or(u8::MAX);
    }
    if let Some(opens) = args.choice("opens") {
        unit.opens = match opens {
            "fixed" => Opens::Fixed,
            "turn" => Opens::Turn,
            "tilt" => Opens::Tilt,
            "slide" => Opens::Slide,
            "lift_slide" => Opens::LiftSlide,
            _ => Opens::TiltTurn,
        };
    }
    if let Some(hinge) = args.choice("hinge") {
        unit.hinge = match hinge {
            "right" => Hand::Right,
            _ => Hand::Left,
        };
    }
    if let Some(threshold) = args.number("threshold") {
        unit.threshold = (threshold > 0.0).then_some(threshold);
    } else if had_flat && !unit.slides() {
        // A door keeps its panes when it opens in another way.
        unit.threshold = Some(Unit::FLAT);
    }
    set_bars(&mut unit.bars, args)?;
    if unit.bars.is_some() && args.given("bars") && !unit.is_glazed() {
        return Err(bad(
            "bars",
            "a house door has no pane; with a threshold=20 it is a terrace door with one",
            "Eine Haustür hat keine Scheibe; mit schwelle=20 ist sie eine Terrassentür und hat eine",
        ));
    }
    window.order.set(args)?;
    if let Some(material) = material(args)? {
        material.clone_into(&mut window.material);
    }
    if let Some(remark) = word(args, "remark")? {
        window.remark = remark;
    }
    Ok(())
}

fn set_place(rules: &mut Installation, args: &Args) -> Result<(), CommandError> {
    match (args.choice("place"), args.number("setback")) {
        (Some(_), Some(_)) => {
            return Err(bad(
                "setback",
                "give the place or a setback, not both",
                "Es geht nur eines von beiden: Lage oder Rücksprung",
            ));
        }
        (Some(place), None) => {
            rules.place = match place {
                "middle" => Place::Middle,
                "front" => Place::Front,
                _ => Place::Flush,
            };
        }
        (None, Some(setback)) => rules.place = Place::Setback(setback),
        (None, None) => {}
    }
    Ok(())
}

fn wanted(args: &Args, name: &str) -> Option<Wanted> {
    args.choice(name).map(|wanted| match wanted {
        "yes" => Wanted::Yes,
        "no" => Wanted::No,
        _ => Wanted::ByWall,
    })
}

type Slot = (&'static str, fn(&mut Installation) -> &mut f64);

/// Puts the lengths that are given where they belong.
fn set_lengths(rules: &mut Installation, args: &Args, slots: &[Slot]) {
    for (name, slot) in slots {
        if let Some(value) = args.number(name) {
            *slot(rules) = value;
        }
    }
}

fn set_fit(rules: &mut Installation, args: &Args) -> Result<(), CommandError> {
    set_place(rules, args)?;
    let slots: [Slot; 4] = [
        ("gap_sides", |rules| &mut rules.gaps.sides),
        ("gap_top", |rules| &mut rules.gaps.top),
        ("support_length", |rules| &mut rules.support.length),
        ("surround_width", |rules| &mut rules.surround.width),
    ];
    set_lengths(rules, args, &slots);
    rules.gaps.bottom = args.number("gap_bottom").or(rules.gaps.bottom);
    if let Some(support) = args.choice("support") {
        rules.support.kind = match support {
            "rail" => SupportKind::Rail,
            "none" => SupportKind::None,
            _ => SupportKind::Blocks,
        };
    }
    if let Some(made) = wanted(args, "surround") {
        rules.surround.made = made;
    }
    set_shutter(rules, args)
}

fn set_shutter(rules: &mut Installation, args: &Args) -> Result<(), CommandError> {
    let names = ["box_height", "box_depth", "box_place"];
    if !names.iter().any(|name| args.given(name)) {
        return Ok(());
    }
    let present = rules.shutter;
    let height = args.number("box_height");
    if height == Some(0.0) {
        rules.shutter = None;
        return Ok(());
    }
    let missing = |name: &str, en: &str, de: &str| {
        bad(
            name,
            format!("say how {en} the shutter box is"),
            format!("Es fehlt, wie {de} der Rollladenkasten ist"),
        )
    };
    let height = height.or(present.map(|shutter| shutter.height));
    let depth = args.number("box_depth");
    let depth = depth.or(present.map(|shutter| shutter.depth));
    let place = args.choice("box_place").map(|place| match place {
        "before_lintel" => BoxPlace::BeforeLintel,
        _ => BoxPlace::OverFrame,
    });
    let place = place.or(present.map(|shutter| shutter.place));
    rules.shutter = Some(Shutter {
        height: height.ok_or_else(|| missing("box_height", "high", "hoch"))?,
        depth: depth.ok_or_else(|| missing("box_depth", "deep", "tief"))?,
        place: place.unwrap_or_default(),
    });
    Ok(())
}

fn set_outside(rules: &mut Installation, args: &Args) -> Result<(), CommandError> {
    if args.flag("by_wall") == Some(true) {
        let outside = &mut rules.outside;
        (outside.reveal, outside.sill) = (Board::ByWall, Board::ByWall);
        (outside.wedge, outside.sheets, outside.facade) = (Wanted::ByWall, None, None);
    }
    let slots: [Slot; 5] = [
        ("cover", |rules| &mut rules.outside.cover),
        ("slope", |rules| &mut rules.outside.slope),
        ("overhang", |rules| &mut rules.outside.overhang),
        ("tuck", |rules| &mut rules.outside.tuck),
        ("clear", |rules| &mut rules.outside.clear),
    ];
    set_lengths(rules, args, &slots);
    let outside = &mut rules.outside;
    if let Some(thickness) = args.number("reveal") {
        outside.reveal = Board::Thick(thickness);
    }
    if let Some(thickness) = args.number("sill") {
        outside.sill = Board::Thick(thickness);
    }
    outside.sheets = args.number("sheets").or(outside.sheets);
    outside.facade = args.number("facade").or(outside.facade);
    if let Some(wedge) = wanted(args, "wedge") {
        outside.wedge = wedge;
    }
    if let Some(ends) = args.choice("ends") {
        outside.ends = match ends {
            "turned_up" => SillEnds::TurnedUp,
            "plain" => SillEnds::Plain,
            _ => SillEnds::Caps,
        };
    }
    if let Some(material) = word(args, "reveal_material")? {
        outside.reveal_material = material;
    }
    if let Some(material) = word(args, "sill_material")? {
        outside.sill_material = material;
    }
    Ok(())
}

fn set_inside(rules: &mut Installation, args: &Args) -> Result<(), CommandError> {
    if args.flag("by_wall") == Some(true) {
        let inside = &mut rules.inside;
        (inside.reveal, inside.sill) = (Board::ByWall, Board::ByWall);
        (inside.sheets, inside.lining) = (None, None);
    }
    let slots: [Slot; 3] = [
        ("cover", |rules| &mut rules.inside.cover),
        ("overhang", |rules| &mut rules.inside.overhang),
        ("ears", |rules| &mut rules.inside.ears),
    ];
    set_lengths(rules, args, &slots);
    let inside = &mut rules.inside;
    if let Some(thickness) = args.number("reveal") {
        inside.reveal = Board::Thick(thickness);
    }
    if let Some(thickness) = args.number("sill") {
        inside.sill = Board::Thick(thickness);
    }
    inside.sheets = args.number("sheets").or(inside.sheets);
    inside.lining = args.number("lining").or(inside.lining);
    if let Some(material) = word(args, "reveal_material")? {
        inside.reveal_material = material;
    }
    if let Some(material) = word(args, "sill_material")? {
        inside.sill_material = material;
    }
    Ok(())
}

/// Brings frame, opening and gaps in line after a change. What is held stays and the other one follows; if that was
/// given as well, the gaps take up the difference.
fn settle_sizes(window: &mut WindowPlan, args: &Args) -> Result<(), CommandError> {
    let given = |names: [&str; 2]| names.map(|name| args.number(name));
    let frame = given(["frame_width", "frame_height"]);
    let opening = given(["width", "height"]);
    let (unit, host) = (&mut window.unit, &mut window.host);
    let sizes = [
        (&mut unit.width, frame[0]),
        (&mut unit.height, frame[1]),
        (&mut host.width, opening[0]),
        (&mut host.height, opening[1]),
    ];
    for (size, given) in sizes {
        *size = given.unwrap_or(*size);
    }
    let refused = |window: &WindowPlan, error| CommandError::Refused(window.refusal(&error));
    let other = match window.hold {
        Hold::Frame => {
            let size = frato_window::opening_for(&window.unit, &window.rules, &window.host);
            let [width, height] = size.map_err(|error| refused(window, error))?;
            window.host.width = opening[0].unwrap_or(width);
            window.host.height = opening[1].unwrap_or(height);
            opening
        }
        Hold::Opening => {
            let size = frato_window::frame_for(&window.unit, &window.rules, &window.host);
            let [width, height] = size.map_err(|error| refused(window, error))?;
            window.unit.width = frame[0].unwrap_or(width);
            window.unit.height = frame[1].unwrap_or(height);
            frame
        }
    };
    if other.iter().any(Option::is_some) {
        let gaps = frato_window::gaps_for(&window.unit, &window.rules, &window.host);
        window.rules.gaps = gaps.map_err(|error| refused(window, error))?;
    }
    Ok(())
}

/// Why the sizes of a window cannot be: because of the wall if its opening cannot be there either.
fn unsettled(
    plans: &Plans,
    window: &WindowPlan,
    mut opening: Opening,
    error: CommandError,
) -> CommandError {
    if window.hold == Hold::Frame {
        // The opening would follow from the frame, and there is none.
        return error;
    }
    opening.position += (opening.width - window.host.width) / 2.0;
    (opening.width, opening.height) = (window.host.width, window.host.height);
    wall_against(plans, opening).map_or(error, CommandError::Refused)
}

/// Lets the window and its opening fit each other after its rules or the opening have changed.
pub(crate) fn refit(plans: &mut Plans, window: &mut WindowPlan) -> Result<(), CommandError> {
    let places = window.opening.and_then(|own| places_of(plans, own));
    if places.is_some_and(|places| places.is_shared) {
        // Its field may be another one now. `window_follow.rs` finds that and fits it in.
        return Ok(());
    }
    let own = window.opening.and_then(|own| opening_in(plans, own));
    if let Some((wall, opening)) = own {
        window.host = host_of(wall, opening);
    }
    settle(plans, window, &Args::default())
}

/// Works out the sizes after a change of a window. Its opening follows, but between drawn timbers the window has the
/// size of what these leave free.
fn settle(plans: &mut Plans, window: &mut WindowPlan, args: &Args) -> Result<(), CommandError> {
    let places = window.opening.and_then(|own| places_of(plans, own));
    if let Some(places) = places.filter(|places| places.is_shared) {
        let mut sizes = ["width", "height"].into_iter();
        let held = (args.choice("hold") == Some("frame")).then_some("hold");
        if let Some(name) = sizes.find(|name| args.given(name)).or(held) {
            return Err(of_field(name, Some(places.opening)));
        }
        if let Some(place) = places.of(window) {
            window.host = host_of(&places.wall, place);
            window.spot = Spot::of(&places.wall, place);
        }
        let is_ordered = ["frame_width", "frame_height"]
            .iter()
            .any(|name| args.given(name));
        if window.hold == Hold::Frame && !is_ordered {
            // `window_follow.rs` lets it go by its field and says so.
            return Ok(());
        }
        window.hold = Hold::Opening;
        return settle_sizes(window, args);
    }
    settle_sizes(window, args).map_err(|error| {
        let own = window.opening.and_then(|own| opening_in(plans, own));
        match own.map(|(_, opening)| opening.clone()) {
            Some(opening) => unsettled(plans, window, opening, error),
            None => error,
        }
    })?;
    resize_opening(plans, window);
    Ok(())
}

/// A size that the timbers in an opening do not leave to the window. One that does not come to be has no number.
fn of_field(name: &str, opening: Option<OpeningId>) -> CommandError {
    let [en, de] = match opening {
        Some(OpeningId(id)) => [format!("opening {id}"), format!("Öffnung {id}")],
        None => ["the opening", "Öffnung"].map(str::to_owned),
    };
    bad(
        name,
        format!(
            "timbers stand in {en}, so a window there has the size of its field; give the opening another width or height"
        ),
        format!(
            "In der {de} stehen Hölzer, ein Fenster hat dort die Größe seines Feldes. Gib der Öffnung eine andere Breite oder Höhe"
        ),
    )
}

/// Gives the opening the size that its window needs; its middle and its sill stay.
fn resize_opening(plans: &mut Plans, window: &mut WindowPlan) {
    for plan in plans_mut(plans) {
        let set = &mut plan.set;
        let mut openings = set.openings.iter_mut();
        let Some(opening) = openings.find(|own| Some(own.id.0) == window.opening) else {
            continue;
        };
        let (width, height) = (window.host.width, window.host.height);
        opening.position += (opening.width - width) / 2.0;
        (opening.width, opening.height) = (width, height);
        if let Some(wall) = set.walls.iter().find(|wall| wall.id == opening.wall) {
            window.spot = Spot::of(wall, opening);
        }
        return;
    }
}

/// The numbers of the windows with their sizes.
fn answer(windows: &[&WindowPlan]) -> Result<Value, CommandError> {
    let mut all = Vec::with_capacity(windows.len());
    for window in windows {
        let mut value = window.measures().map_err(CommandError::Refused)?;
        value.insert("window".into(), json!(window.number));
        value.insert("opening".into(), json!(window.opening));
        value.insert("field".into(), json!(window.field.saturating_add(1)));
        all.push(Value::Object(value));
    }
    Ok(match all.len() {
        1 => all.remove(0),
        _ => json!({ "windows": all }),
    })
}

/// Where a new window goes.
enum Target {
    /// Into the opening with this number.
    Present(u32),
    /// Into an opening that is made for it, in this wall and at this distance from its start.
    New(Box<Wall>, f64),
}

/// The openings with these numbers.
fn targets(plans: &Plans, numbers: Vec<u32>) -> Result<Vec<Target>, CommandError> {
    let mut numbers = numbers.into_iter();
    numbers.try_fold(Vec::new(), |mut all, number| {
        if opening_in(plans, number).is_none() {
            return Err(bad(
                "opening",
                format!("there is no opening {number}"),
                format!("Es gibt keine Öffnung {number}"),
            ));
        }
        all.push(Target::Present(number));
        Ok(all)
    })
}

fn target(plans: &Plans, args: &Args) -> Result<Target, CommandError> {
    let mut all = walls_of(plans);
    // With one wall there is no doubt which is meant.
    let only = match (all.next(), all.next()) {
        (Some(only), None) => Some(only.id),
        _ => None,
    };
    let (Some(id), Some(position)) = place(plans, args, only)? else {
        return Err(bad(
            "at",
            "point at a wall or an opening, or give the number of the wall and the distance from its start",
            "Auf eine Wand oder eine Öffnung zeigen, oder die Nummer der Wand und den Abstand vom Wandanfang nennen",
        ));
    };
    let wall = walls_of(plans).find(|wall| wall.id == id);
    let wall = wall.ok_or_else(|| unknown_wall(id.0))?;
    let openings = plans_of(plans).flat_map(|(_, plan)| &plan.set.openings);
    let mut own: Vec<&Opening> = openings.filter(|opening| opening.wall == id).collect();
    let present = match args.vector("at") {
        Some(at) => {
            own.retain(|own| (0.0..=own.width).contains(&(position - own.position)));
            // Of two above each other the point says which one is meant, if it lies on one of them.
            let up = at.z - wall.base;
            let hit = own
                .iter()
                .find(|own| (0.0..=own.height).contains(&(up - own.sill)));
            hit.or(own.first()).copied()
        }
        None => own
            .into_iter()
            .find(|own| (position - own.position).abs() < 1.0),
    };
    Ok(match present {
        Some(opening) => Target::Present(opening.id.0),
        None => Target::New(Box::new(wall.clone()), position),
    })
}

/// The window in an opening.
fn window_at(plans: &Plans, opening: u32) -> Option<&WindowPlan> {
    windows_of(plans).find(|window| window.opening == Some(opening))
}

/// Every window opening with room for one, every door opening without its door, or both, or those of the wall that is
/// named.
fn empty_openings(plans: &Plans, args: &Args) -> Result<Vec<u32>, CommandError> {
    let wall = match args.count("wall") {
        Some(number) => {
            let number = u32::try_from(number).unwrap_or(u32::MAX);
            if !walls_of(plans).any(|wall| wall.id.0 == number) {
                return Err(unknown_wall(number));
            }
            Some(WallId(number))
        }
        None => None,
    };
    let doors = args.flag("all_doors") == Some(true);
    let windows = args.flag("all") == Some(true);
    let is_kind = |opening: &Opening| match opening.kind {
        OpeningKind::Window => windows,
        OpeningKind::Door => doors,
    };
    let openings = plans_of(plans).flat_map(|(_, plan)| &plan.set.openings);
    let wanted =
        openings.filter(|opening| is_kind(opening) && wall.is_none_or(|wall| opening.wall == wall));
    let empty = wanted.map(|opening| opening.id.0).filter(|id| {
        // One without any field that is large enough is named with its reason.
        let free = free(plans, plans, *id);
        free.is_some_and(|(places, free)| !free.is_empty() || places.all.is_empty())
    });
    let empty: Vec<u32> = empty.collect();
    if empty.is_empty() {
        let in_wall = |own: &WindowPlan| {
            let home = own.opening.and_then(|own| opening_in(plans, own));
            home.is_some_and(|(home, opening)| {
                is_kind(opening) && wall.is_none_or(|wall| home.id == wall)
            })
        };
        let full: Vec<&WindowPlan> = windows_of(plans).filter(|own| in_wall(own)).collect();
        let (en, de) = named(full.iter().map(|own| {
            let title = |language| own.title(language);
            (title(Language::English), title(Language::German))
        }));
        return Err(if !windows && full.is_empty() {
            bad(
                "all_doors",
                "there is no opening for a door yet; `door` makes one",
                "Es gibt noch keine Türöffnung. „tür“ macht eine",
            )
        } else if !windows {
            bad(
                "all_doors",
                format!("every door opening has its door already: {en}"),
                format!("Jede Türöffnung hat schon ihre Tür: {de}"),
            )
        } else if full.is_empty() {
            bad(
                "all",
                "there is no opening for a window yet; `opening` makes one, or `window` with a wall and a distance does both",
                "Es gibt noch keine Fensteröffnung. „öffnung“ macht eine, „fenster“ mit Wand und Abstand macht beides in einem",
            )
        } else {
            bad(
                "all",
                format!("every window opening has its window already: {en}"),
                format!("Jede Fensteröffnung hat schon ihr Fenster: {de}"),
            )
        });
    }
    Ok(empty)
}

/// Puts windows into all these openings, or into none. `drawn` are the plans of the drawing, and `checked` is what became of
/// these plans as they are, which is brought up to date.
fn fill_openings(
    plans: &mut Plans,
    (drawn, checked): (&Plans, &mut Plans),
    args: &Args,
    openings: &[u32],
    ground: &Ground,
) -> Result<BTreeSet<u32>, CommandError> {
    let mut made = BTreeSet::new();
    for opening in openings {
        let target = Target::Present(*opening);
        made.extend(new_windows(plans, args, target, ground)?);
    }
    // What a wall says against it comes to light when the wall is built.
    let present: Vec<&Recipe> = drawn.values().map(|plan| &plan.recipe).collect();
    let after = settled(
        plans.clone(),
        ground.building,
        &present,
        &BTreeSet::new(),
        Vec::new(),
        &mut Vec::new(),
    );
    let (after, _) = after.map_err(CommandError::Refused)?;
    for (id, plan) in &after {
        if checked.get(id) != Some(plan) {
            plan.recipe.build().map_err(CommandError::Refused)?;
        }
    }
    *checked = after;
    Ok(made)
}

/// Puts windows into those of the openings that can take one beside the ones before. For each of the others there is a
/// message that names it and the reason.
fn fill_what_fits(
    plans: &mut Plans,
    args: &Args,
    openings: &[u32],
    ground: &Ground,
) -> Result<(BTreeSet<u32>, Vec<Message>), CommandError> {
    let drawn = plans.clone();
    let mut checked = plans.clone();
    let mut with = plans.clone();
    if let Ok(made) = fill_openings(&mut with, (&drawn, &mut checked), args, openings, ground) {
        *plans = with;
        return Ok((made, Vec::new()));
    }
    let mut made = BTreeSet::new();
    let mut left = Vec::new();
    for opening in openings {
        with.clone_from(plans);
        match fill_openings(&mut with, (&drawn, &mut checked), args, &[*opening], ground) {
            Ok(own) => {
                made.extend(own);
                std::mem::swap(plans, &mut with);
            }
            Err(error) => left.push((*opening, error)),
        }
    }
    let said = left.iter().filter_map(|(opening, error)| {
        let reason = match error {
            CommandError::BadParameter { message, .. }
            | CommandError::NotAvailable(message)
            | CommandError::Refused(message) => message,
            CommandError::Unknown(_) => return None,
        };
        let mut homes = plans_of(plans);
        let (own, plan) = homes.find_map(|(_, plan)| {
            let mut openings = plan.set.openings.iter();
            Some((openings.find(|own| own.id.0 == *opening)?, plan))
        })?;
        let wall = own.wall.0;
        let (none_en, none_de) = match own.kind {
            OpeningKind::Window => ("no window", "kein Fenster"),
            OpeningKind::Door => ("no door", "keine Tür"),
        };
        Some(Message::new(
            format!(
                "{}, opening {opening}: {none_en}. {}",
                plan.wall_name(wall, Language::English),
                capital(&reason.en)
            ),
            format!(
                "{}, Öffnung {opening}: {none_de}. {}",
                plan.wall_name(wall, Language::German),
                reason.de
            ),
        ))
    });
    let said: Vec<Message> = said.collect();
    if made.is_empty() {
        return Err(match left.into_iter().next() {
            // What was typed fits nowhere.
            Some((_, error @ CommandError::BadParameter { .. })) => error,
            _ => CommandError::Refused(none_fits(&said)),
        });
    }
    Ok((made, said))
}

/// The reasons of the first openings, and how many more there are.
fn none_fits(reasons: &[Message]) -> Message {
    let (first, more) = reasons.split_at(reasons.len().min(3));
    let join = |text: fn(&Message) -> &str| first.iter().map(text).collect::<Vec<_>>().join(" ");
    let mut message = Message::new(join(|own| &own.en), join(|own| &own.de));
    if !more.is_empty() {
        let count = more.len();
        message
            .en
            .push_str(&format!(" The same goes for {count} more."));
        message
            .de
            .push_str(&format!(" So geht es noch {count} weiteren."));
    }
    message
}

/// What a new window takes from the drawing.
struct Ground<'a> {
    building: &'a crate::building::Building,
    name: &'a str,
    language: Language,
    like: Option<&'a WindowPlan>,
    /// Of the drawing. What a group says of windows holds for the new ones in its walls.
    groups: &'a DetailGroups,
    materials: &'a Materials,
    /// The names of the materials in the drawing.
    used: &'a BTreeSet<String>,
    usual: &'a UsualWindow,
}

impl Ground<'_> {
    /// The rules as delivered, with the names of the timbers as this drawing has them.
    fn usual_rules(&self) -> Installation {
        let mut rules = Installation::default();
        for name in [
            &mut rules.outside.reveal_material,
            &mut rules.inside.reveal_material,
            &mut rules.inside.sill_material,
        ] {
            let is_german = self.language == Language::German;
            *name = self.materials.usual_word(name, is_german, self.used);
        }
        rules
    }

    /// Takes away again what the settings put into a window that has no pane for it, or too small a one.
    fn fit_usual(&self, window: &mut WindowPlan, args: &Args) {
        if self.like.is_some() {
            return;
        }
        let is_glazed = window.unit.is_glazed();
        if !is_glazed && !args.given("glass") {
            window.order.glass.clear();
        }
        let is_tight = || {
            let built = frato_window::build(&window.unit, &window.rules, &window.host);
            matches!(built, Err(WindowError::TightBars { .. }))
        };
        if !args.given("bars") && (!is_glazed || is_tight()) {
            window.unit.bars = None;
        }
    }

    /// Says which of the new windows go without the usual bars, because their panes are too small.
    fn without_bars(&self, made: &[&WindowPlan], args: &Args) -> Option<Message> {
        let bars = self.usual.typed.as_ref()?;
        if self.like.is_some() || args.given("bars") {
            return None;
        }
        let without = made.iter();
        let without = without.filter(|own| own.unit.is_glazed() && own.unit.bars.is_none());
        let titles = without.map(|own| [Language::English, Language::German].map(|l| own.title(l)));
        let titles: Vec<(String, String)> = titles.map(|[en, de]| (en, de)).collect();
        if titles.is_empty() {
            return None;
        }
        let (en, de) = named(titles.into_iter());
        Some(Message::new(
            format!(
                "No glazing bars in {en}: the usual ones from the settings, {bars}, do not fit there."
            ),
            format!(
                "Ohne Sprossen: {de}. Die üblichen aus den Einstellungen, {bars}, passen dort nicht."
            ),
        ))
    }

    /// It gets its number when it is certain that it fits.
    fn window(&self, wall: &Wall, opening: &Opening) -> WindowPlan {
        let like = self.like;
        let wood = || WOOD.get(self.language).to_owned();
        let kind = kind_of(opening);
        // A house door does not tilt.
        let usual = Unit {
            kind,
            opens: match kind {
                Kind::Door => Opens::Turn,
                Kind::Window => Opens::default(),
            },
            bars: self.usual.bars.clone(),
            ..Unit::default()
        };
        let usual_order = || Order {
            glass: self.usual.glass.clone(),
            ..Order::default()
        };
        WindowPlan {
            number: 0,
            name: self.name.to_owned(),
            storey: wall.storey.clone(),
            language: self.language,
            opening: Some(opening.id.0),
            field: 0,
            hold: Hold::Opening,
            unit: like.map_or(usual, |like| Unit {
                kind,
                ..like.unit.clone()
            }),
            rules: like.map_or_else(
                || {
                    let own = rules_for(self.groups, wall, opening);
                    own.map_or_else(|| self.usual_rules(), |(rules, _)| rules.clone())
                },
                |like| like.rules.clone(),
            ),
            host: host_of(wall, opening),
            spot: Spot::of(wall, opening),
            material: like.map_or_else(wood, |like| like.material.clone()),
            remark: like.map_or_else(String::new, |like| like.remark.clone()),
            order: like.map_or_else(usual_order, |like| like.order.clone()),
        }
    }
}

/// Puts windows into all free fields between the timbers in an opening, which takes the size that was typed. None if no
/// timber stands in it, or no field is free.
fn windows_between(
    plans: &mut Plans,
    args: &Args,
    (wall, mut opening): (&Wall, Opening),
    ground: &Ground,
) -> Result<Option<Vec<u32>>, CommandError> {
    let was = opening.width;
    opening.width = args.number("width").unwrap_or(was);
    opening.height = args.number("height").unwrap_or(opening.height);
    let mut with = plans.clone();
    let home = plans_mut(&mut with).find(|plan| plan.wall(wall.id.0).is_some());
    let home = home.ok_or_else(|| unknown_wall(wall.id.0))?;
    let mut present = home.set.openings.iter_mut();
    let found = present.find(|own| own.id == opening.id);
    let is_new = found.is_none();
    match found {
        Some(own) => {
            opening.position += (was - opening.width) / 2.0;
            own.clone_from(&opening);
        }
        None => {
            opening.position = near_edge(args, opening.position, opening.width);
            home.set.openings.push(opening.clone());
        }
    }
    let places = free(&with, plans, opening.id.0);
    let Some((places, free)) = places.filter(|(places, _)| places.is_shared) else {
        return Ok(None);
    };
    if free.is_empty() && places.refusal().is_none() {
        return Ok(None);
    }
    let mut sizes = ["frame_width", "frame_height"].into_iter();
    if let Some(name) = sizes.find(|name| args.given(name)) {
        return Err(of_field(name, (!is_new).then_some(opening.id)));
    }
    let mut window = ground.window(wall, &opening);
    set_unit(&mut window, args)?;
    set_place(&mut window.rules, args)?;
    let made = fill(&mut with, &window, &places, &free, |own| {
        ground.fit_usual(own, args);
    });
    let made = made.map_err(CommandError::Refused)?;
    *plans = with;
    Ok(Some(made))
}

/// Makes a window in an opening, or an opening with a window, or several if timbers divide the opening. The answer is
/// their numbers.
fn new_windows(
    plans: &mut Plans,
    args: &Args,
    target: Target,
    ground: &Ground,
) -> Result<Vec<u32>, CommandError> {
    let is_new = matches!(target, Target::New(..));
    let (wall, mut opening) = match target {
        Target::Present(number) => {
            if let Some((wall, opening)) = opening_in(plans, number) {
                let own = (&wall.clone(), at_height(opening, args));
                if let Some(made) = windows_between(plans, args, own, ground)? {
                    return Ok(made);
                }
            }
            if let Some(window) = window_at(plans, number) {
                let [en, de] = [Language::English, Language::German].map(|l| window.title(l));
                return Err(bad(
                    "opening",
                    format!("{en} is in this opening already"),
                    format!("In dieser Öffnung ist schon {de}"),
                ));
            }
            let found = opening_in(plans, number);
            let (wall, opening) = found.ok_or_else(|| unknown_wall(0))?;
            (wall.clone(), opening.clone())
        }
        Target::New(wall, position) => {
            let id = OpeningId(next_opening(plans));
            let (width, height, sill) = ground.like.map_or((1200.0, 1200.0, 900.0), |like| {
                (like.host.width, like.host.height, like.spot.sill)
            });
            let opening = Opening::window(id, wall.id, position, width, height, sill);
            let own = (&*wall, at_height(&opening, args));
            if let Some(made) = windows_between(plans, args, own, ground)? {
                return Ok(made);
            }
            (*wall, opening)
        }
    };
    opening = at_height(&opening, args);
    let mut window = ground.window(&wall, &opening);
    set_unit(&mut window, args)?;
    set_place(&mut window.rules, args)?;
    if args.given("frame_width") || args.given("frame_height") {
        window.hold = Hold::Frame;
        // The size that is not given comes from the opening.
        let host = &mut window.host;
        host.width = args.number("width").unwrap_or(host.width);
        host.height = args.number("height").unwrap_or(host.height);
        let size = frato_window::frame_for(&window.unit, &window.rules, &window.host);
        let size = size.map_err(|error| CommandError::Refused(window.refusal(&error)))?;
        [window.unit.width, window.unit.height] = size;
    }
    let settled = settle_sizes(&mut window, args);
    if is_new {
        opening.width = window.host.width;
        opening.height = window.host.height;
        opening.position = near_edge(args, opening.position, opening.width);
    }
    if is_new && (settled.is_ok() || window.hold == Hold::Opening) {
        within_wall(&wall, &opening)?;
    }
    settled.map_err(|error| unsettled(plans, &window, opening.clone(), error))?;
    ground.fit_usual(&mut window, args);
    window.output().map_err(CommandError::Refused)?;
    let number = window_number(plans, window.opening);
    window.number = number;

    let home = plans_mut(plans).find(|plan| plan.wall(wall.id.0).is_some());
    let home = home.ok_or_else(|| unknown_wall(wall.id.0))?;
    if is_new {
        home.set.openings.push(opening);
    } else if let Some(own) = home
        .set
        .openings
        .iter_mut()
        .find(|own| own.id == opening.id)
    {
        own.sill = opening.sill;
    }
    resize_opening(plans, &mut window);
    let own = plans.next_id();
    let name = window.title(window.language);
    let recipe = Recipe::Window(Box::new(window));
    plans.insert(own, Planned { name, recipe });
    Ok(vec![number])
}

/// The opening at the height that was typed.
fn at_height(opening: &Opening, args: &Args) -> Opening {
    Opening {
        sill: args.number("sill").unwrap_or(opening.sill),
        ..opening.clone()
    }
}

/// Refuses a command that says which window and not what of it.
fn need_change(args: &Args, name: &str, example: &str) -> Result<(), CommandError> {
    let about = ["elements", "windows", "preset"];
    if args.names().iter().any(|name| !about.contains(name)) {
        return Ok(());
    }
    Err(bad(
        name,
        "give at least one thing to change",
        format!("Es fehlt, was sich ändern soll, zum Beispiel {example}"),
    ))
}

/// A part of the rules that has a command of its own.
struct Section {
    title: Message,
    /// A parameter to name if nothing is given, and what it is called.
    example: (&'static str, &'static str),
    /// Takes this part from another window.
    take: fn(&mut Installation, Installation),
    set: fn(&mut Installation, &Args) -> Result<(), CommandError>,
}

impl Session {
    /// The windows a command means: the one with the number, those of the elements, or the only one.
    fn meant_windows(&self, args: &Args, or_only: bool) -> Result<BTreeSet<u32>, CommandError> {
        let foreign = Message::new(
            "None of the elements belongs to a window.",
            "Keines der Teile gehört zu einem Fenster.",
        );
        let meant = self.meant_units(args, "windows", or_only, unknown_window, foreign);
        let plans = self.history.state().constructions.plans();
        let is_there = |number: &u32| windows_of(&plans).any(|own| own.number == *number);
        let mut wanted = args.numbers_of("windows").into_iter().flatten();
        match wanted.find(|number| !is_there(number)) {
            Some(number) => Err(known_windows(&plans, number)),
            None => meant,
        }
    }

    /// The window that another one is to be like.
    fn window_like(&self, args: &Args) -> Result<Option<WindowPlan>, CommandError> {
        let Some(element) = args.element("like") else {
            return Ok(None);
        };
        let constructions = &self.history.state().constructions;
        let owner = constructions.owners().get(&element).copied();
        let owner = owner.and_then(|(id, _)| constructions.iter().find(|c| c.id == id));
        match owner.map(|construction| &construction.recipe) {
            Some(Recipe::Window(window)) => Ok(Some(window.as_ref().clone())),
            _ => Err(bad(
                "like",
                "is no part of a window",
                "Das ist kein Teil eines Fensters",
            )),
        }
    }

    fn windows_create(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let like = self.window_like(args)?;
        let name = name(args)?.unwrap_or_default();
        let all = ["all", "all_doors"]
            .iter()
            .any(|name| args.flag(name) == Some(true));
        let one_place = ["at", "position", "opening", "name"];
        if let Some(name) = one_place.iter().find(|name| all && args.given(name)) {
            return Err(bad(
                name,
                "does not go with `all`",
                "Das geht nicht für alle Öffnungen auf einmal",
            ));
        }
        let title = Message::new("Put in window", "Fenster einbauen");
        let groups = self.history.state().details.clone();
        let materials = self.materials.clone();
        let used = material_names(self.history.state());
        let usual = &UsualWindow::of(&self.usual_window[0], &self.usual_window[1]);
        let mut left = Vec::new();
        let building = self.history.state().building.clone();
        let outcome = self.edit_plans(title, |plans| {
            let ground = Ground {
                building: &building,
                name: &name,
                language: language(plans, args)?,
                like: like.as_ref(),
                groups: &groups,
                materials: &materials,
                used: &used,
                usual,
            };
            let made = if all {
                let openings = empty_openings(plans, args)?;
                let (made, without) = fill_what_fits(plans, args, &openings, &ground)?;
                left = without;
                made
            } else {
                let targets = match args.numbers_of("opening") {
                    Some(numbers) => targets(plans, numbers)?,
                    None => vec![target(plans, args)?],
                };
                let is_one = targets.len() == 1;
                if !is_one && args.given("name") {
                    return Err(bad(
                        "name",
                        "can only be given for one window",
                        "Das geht nur für ein einzelnes Fenster",
                    ));
                }
                let mut made = BTreeSet::new();
                for target in targets {
                    let place = match &target {
                        Target::Present(number) if !is_one => Some(*number),
                        _ => None,
                    };
                    let own = new_windows(plans, args, target, &ground);
                    made.extend(own.map_err(|error| match place {
                        Some(number) => of_opening(error, number),
                        None => error,
                    })?);
                }
                made
            };
            let made = windows_of(plans).filter(|window| made.contains(&window.number));
            let made: Vec<&WindowPlan> = made.collect();
            left.extend(ground.without_bars(&made, args));
            answer(&made)
        });
        let mut outcome = self.with_fields(self.with_gaps(outcome?, args));
        outcome.notes.append(&mut left);
        Ok(outcome)
    }

    /// Says why there are several windows in one opening.
    fn with_fields(&self, mut outcome: Outcome) -> Outcome {
        let opening = |value: &Value| value.get("opening")?.as_u64();
        let of_many = outcome.value.get("windows").and_then(Value::as_array);
        let all = of_many.into_iter().flatten().chain([&outcome.value]);
        let all: BTreeSet<u64> = all.filter_map(opening).collect();
        let plans = self.history.state().constructions.plans();
        let places = all.into_iter();
        let places = places.filter_map(|id| places_of(&plans, u32::try_from(id).ok()?));
        for note in places.flat_map(|places| places.say_divided(&plans)) {
            // What is new was said when the windows were shared out.
            if !outcome.notes.contains(&note) {
                outcome.notes.push(note);
            }
        }
        outcome
    }

    /// Says it if the sizes that were typed leave a gap that nobody builds.
    fn with_gaps(&self, mut outcome: Outcome, args: &Args) -> Outcome {
        let sizes = [
            "frame_width",
            "frame_height",
            "width",
            "height",
            "gap_sides",
        ];
        if !sizes.iter().any(|name| args.given(name)) {
            return outcome;
        }
        let numbers = |value: &Value| value.get("window")?.as_u64();
        let of_many = outcome.value.get("windows").and_then(Value::as_array);
        let of_many = of_many.into_iter().flatten();
        let touched: BTreeSet<u64> = of_many
            .chain([&outcome.value])
            .filter_map(numbers)
            .collect();
        let plans = self.history.state().constructions.plans();
        let touched = windows_of(&plans).filter(|own| touched.contains(&own.number.into()));
        outcome.notes.extend(touched.filter_map(unusual_gap));
        outcome
    }

    /// Changes the windows that are meant as one undo step.
    fn edit_windows(
        &mut self,
        title: Message,
        meant: &BTreeSet<u32>,
        args: &Args,
        change: impl Fn(&mut WindowPlan) -> Result<(), CommandError>,
    ) -> Result<Outcome, CommandError> {
        self.edit_plans(title, |plans| {
            language(plans, args)?;
            let windows = windows_of(plans).filter(|window| meant.contains(&window.number));
            let mut windows: Vec<WindowPlan> = windows.cloned().collect();
            for window in &mut windows {
                change(window)?;
                settle(plans, window, args)?;
            }
            change_windows(plans, |window| {
                if let Some(changed) = windows.iter().find(|own| own.number == window.number) {
                    window.clone_from(changed);
                }
                Ok(())
            })?;
            answer(&windows.iter().collect::<Vec<_>>())
        })
        .map(|outcome| self.with_gaps(outcome, args))
    }

    fn windows_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_windows(args, true)?;
        need_change(args, "frame_width", "die Rahmenbreite")?;
        if args.given("name") && meant.len() > 1 {
            return Err(bad(
                "name",
                "can only be given for one window",
                "Das geht nur für ein einzelnes Fenster",
            ));
        }
        let name = name(args)?;
        let title = Message::new("Change window", "Fenster ändern");
        self.edit_windows(title, &meant, args, |window| {
            if let Some(name) = &name {
                window.name.clone_from(name);
            }
            let given = |names: [&str; 2]| names.iter().any(|name| args.given(name));
            match args.choice("hold") {
                Some("frame") => window.hold = Hold::Frame,
                Some(_) => window.hold = Hold::Opening,
                // Who gives the size of the frame has ordered it, as with a new window.
                None if given(["frame_width", "frame_height"]) && !given(["width", "height"]) => {
                    window.hold = Hold::Frame;
                }
                None => {}
            }
            set_unit(window, args)
        })
    }

    fn change_rules(&mut self, args: &Args, section: Section) -> Result<Outcome, CommandError> {
        let meant = self.meant_windows(args, true)?;
        need_change(args, section.example.0, section.example.1)?;
        let like = self.window_like(args)?;
        self.edit_windows(section.title, &meant, args, |window| {
            if let Some(like) = &like {
                (section.take)(&mut window.rules, like.rules.clone());
            }
            (section.set)(&mut window.rules, args)
        })
    }

    fn windows_fit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let section = Section {
            title: Message::new("Fit of the window", "Einbau des Fensters"),
            example: ("gap_sides", "die Fuge seitlich"),
            take: |rules, like| {
                *rules = Installation {
                    outside: std::mem::take(&mut rules.outside),
                    inside: std::mem::take(&mut rules.inside),
                    ..like
                };
            },
            set: set_fit,
        };
        self.change_rules(args, section)
    }

    fn windows_outside(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let section = Section {
            title: Message::new("Window outside", "Fenster außen"),
            example: ("cover", "die Überdeckung"),
            take: |rules, like| rules.outside = like.outside,
            set: set_outside,
        };
        self.change_rules(args, section)
    }

    fn windows_inside(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let section = Section {
            title: Message::new("Window inside", "Fenster innen"),
            example: ("reveal", "die Dicke der Laibungsbretter"),
            take: |rules, like| rules.inside = like.inside,
            set: set_inside,
        };
        self.change_rules(args, section)
    }

    fn windows_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_windows(args, false)?;
        let homes: BTreeSet<u32> = {
            let doc = self.history.state();
            let plans = doc.constructions.plans();
            let gone = windows_of(&plans).filter(|own| meant.contains(&own.number));
            gone.filter_map(|own| own.opening)
                .filter(|home| opening_in(&plans, *home).is_some())
                .collect()
        };
        let title = Message::new("Take out window", "Fenster ausbauen");
        let mut outcome = self.edit_plans(title, |plans| {
            plans.retain(|_, plan| match &plan.recipe {
                Recipe::Window(window) => !meant.contains(&window.number),
                _ => true,
            });
            Ok(json!({ "windows": meant }))
        })?;
        outcome.notes.extend(openings_stay(&homes));
        Ok(outcome)
    }
}

/// A window is taken out of its opening, and whoever wants the wall closed is told how.
fn openings_stay(homes: &BTreeSet<u32>) -> Option<Message> {
    let first = *homes.first()?;
    let list = homes.iter().map(u32::to_string).collect::<Vec<_>>();
    let line = Line::new("wall.opening", t("Close it", "Schließen"));
    let line = match homes.len() {
        1 => line.with("opening", first),
        _ => line.with("opening", homes.iter().copied().collect::<Vec<_>>()),
    };
    let line = line.with("remove", true);
    let (en, de) = line.quoted();
    let (list_en, list_de) = (list.join(", "), list.join(", "));
    let count = homes.len();
    let text = Message::new(
        format!(
            "{} {list_en} {} in the wall. {en} closes {}.",
            plural(count, "Opening", "Openings"),
            plural(count, "stays", "stay"),
            plural(count, "it", "them"),
        ),
        format!(
            "{} {list_de} {} in der Wand. {de} schließt sie.",
            plural(count, "Öffnung", "Öffnungen"),
            plural(count, "bleibt", "bleiben"),
        ),
    );
    Some(text.going_on(line))
}
