//! What walls take from a group of construction details: which group a command means, which build-up a new
//! wall gets, which detail one place has, and what is said about it. Specification: `docs/specs/details.md`.

use std::collections::BTreeSet;
use std::path::PathBuf;

use frato_command::{
    CommandError, DetailGroupView, DetailPartView, DetailView, Language, Message, Text,
};
use frato_wall::{
    BuildUp, Chosen, Direction, GroupMark, JunctionKind, Layer, Opening, Situation, Wall, WallId,
};
use serde_json::Value;

use crate::commands::refused;
use crate::detail_files::Profile;
use crate::detail_groups::{
    AT_ENDS, DetailGroups, Group, MAX_GROUPS, in_opening, is_name, is_shipped, same_name, shipped,
    shipped_by_id, shipped_named, situation_key, situation_name,
};
use crate::detail_words::{sentence, way_of};
use crate::details::written;
use crate::doc::Doc;
use crate::one_level::{ENDS_INSIDE, is_one_level};
use crate::params::{Args, bad, shorten};
use crate::recipe::{Plans, Recipe};
use crate::roofs::roofs_of;
use crate::session::Session;
use crate::specs::t;
use crate::wall_layers;
use crate::wall_plan::{WallPlan, direction, distance, inward};
use crate::walls::{plans_mut, plans_of, walls_of};

/// Whether `none` stands where a name of a group or a detail could stand.
pub(crate) fn is_none(text: &str) -> bool {
    matches!(
        text.trim().to_lowercase().as_str(),
        "" | "ohne" | "none" | "keine"
    )
}

/// Behind the name of a group that is not in the drawing while another one there has its name.
const KEPT: Text = t(" (profile)", " (Profil)");
const FOLDER: Text = t(" (folder)", " (Ordner)");
const SHIPPED: Text = t(" (FratoCAD)", " (FratoCAD)");
const PLAIN: Text = t("", "");

/// The name without what [`KEPT`] or [`SHIPPED`] adds.
fn without(name: &str, added: Text) -> Option<&str> {
    [added.en, added.de].into_iter().find_map(|added| {
        let at = name.len().checked_sub(added.len())?;
        let (bare, end) = name.split_at_checked(at)?;
        same_name(end, added).then_some(bare)
    })
}

pub(crate) fn checked_name(name: &str, param: &str) -> Result<String, CommandError> {
    let name = name.trim();
    let is_free =
        !is_none(name) && without(name, KEPT).is_none() && without(name, FOLDER).is_none();
    if is_name(name) && is_free && without(name, SHIPPED).is_none() {
        return Ok(name.to_owned());
    }
    Err(bad(
        param,
        "must have 1 to 80 characters in one line, without / \\ : * ? \" < > | ;",
        "Der Name muss 1 bis 80 Zeichen in einer Zeile haben, ohne / \\ : * ? \" < > | ;",
    ))
}

pub(crate) fn too_many() -> CommandError {
    refused(
        format!("There can be up to {MAX_GROUPS} groups of details."),
        format!("Es kann bis zu {MAX_GROUPS} Detailgruppen geben."),
    )
}

/// What was built with a group: the numbers of the walls or of the roofs.
#[derive(Debug, Default)]
pub(crate) struct Users {
    pub all: Vec<u32>,
    /// Those that have an older state of it.
    pub older: Vec<u32>,
}

impl Users {
    fn of<'a>(marks: impl Iterator<Item = (u32, &'a Option<GroupMark>)>, group: &Group) -> Self {
        let mut own = Self::default();
        for (number, mark) in marks {
            if let Some(mark) = mark.as_ref().filter(|mark| mark.id == group.id) {
                own.all.push(number);
                if mark.state < group.state {
                    own.older.push(number);
                }
            }
        }
        own.all.sort_unstable();
        own.older.sort_unstable();
        own
    }
}

/// The walls that were built with a group.
pub(crate) fn walls_with(plans: &Plans, group: &Group) -> Users {
    Users::of(walls_of(plans).map(|wall| (wall.id.0, &wall.group)), group)
}

/// The roofs that were made with a group.
pub(crate) fn roofs_with(plans: &Plans, group: &Group) -> Users {
    let roofs = roofs_of(plans).map(|roof| (roof.number, &roof.division.group));
    Users::of(roofs, group)
}

/// The names of the groups and the situations that walls are in for which their group has nothing.
pub(crate) fn unruled<'a>(
    recipes: impl Iterator<Item = &'a Recipe>,
) -> BTreeSet<(String, Situation)> {
    let mut out = BTreeSet::new();
    for recipe in recipes {
        let Recipe::Walls(WallPlan { set, .. }) = recipe else {
            continue;
        };
        if set.walls.iter().all(|wall| wall.group.is_none()) {
            continue;
        }
        let mut meets = |wall: &Wall, situation: Situation| {
            let has_rules = wall.details.situations().any(|own| own == situation);
            if let (Some(mark), false) = (&wall.group, has_rules) {
                out.insert((mark.name.clone(), situation));
            }
        };
        for wall in &set.walls {
            for always in [Situation::End, Situation::Foot, Situation::Head] {
                meets(wall, always);
            }
        }
        let wall = |id: WallId| set.walls.iter().find(|wall| wall.id == id);
        for opening in set
            .openings
            .iter()
            .filter(|opening| opening.detail.is_none())
        {
            if let Some(wall) = wall(opening.wall) {
                meets(wall, in_opening(opening));
            }
        }
        for junction in frato_wall::junctions(set).unwrap_or_default() {
            if let Some(wall) = wall(junction.runs_through) {
                meets(wall, met_at(junction.kind, junction.room_corner));
            }
        }
    }
    out
}

fn met_at(kind: JunctionKind, room_corner: bool) -> Situation {
    match (kind, room_corner) {
        (JunctionKind::Tee, _) => Situation::Tee,
        (JunctionKind::Corner, true) => Situation::Corner,
        (JunctionKind::Corner, false) => Situation::InnerCorner,
    }
}

/// Says it of those that were not there before.
pub(crate) fn say_unruled(
    before: &BTreeSet<(String, Situation)>,
    after: &BTreeSet<(String, Situation)>,
) -> Vec<Message> {
    let fresh: Vec<&(String, Situation)> = after.difference(before).collect();
    let groups: BTreeSet<&String> = fresh.iter().map(|(group, _)| group).collect();
    let notes = groups.into_iter().map(|group| {
        let own = fresh.iter().filter(|(other, _)| other == group);
        let names: Vec<Text> = own.map(|(_, one)| situation_name(*one)).collect();
        let list = |language| {
            let names = names.iter().map(|name| name.get(language));
            names.collect::<Vec<_>>().join(", ")
        };
        Message::new(
            format!(
                "The group {group} has no detail for: {}. The usual rules do it.",
                list(Language::English)
            ),
            format!(
                "Die Gruppe {group} hat kein Detail für: {}. Dort gelten die üblichen Regeln.",
                list(Language::German)
            ),
        )
    });
    notes.collect()
}

/// The wall that a new one ends at from the side of the room, or on either side if that is an inner wall:
/// then the new one is an inner wall too.
fn ends_inside(plans: &Plans, new: &Wall) -> Option<u32> {
    let ends = [(new.start, new.end), (new.end, new.start)];
    let mut hosts = plans_of(plans).flat_map(|(_, plan)| {
        let tolerance = plan.set.junction_tolerance;
        plan.set.walls.iter().map(move |wall| (wall, tolerance))
    });
    let found = hosts.find(|(host, tolerance)| {
        let is_inner = built_as(host) == Some(BuildUp::Inner);
        ends.iter().any(|(here, there)| {
            let is_level = is_one_level(host, new, *here, ENDS_INSIDE);
            let along = (*here - host.start).dot(direction(host));
            let across = (*here - host.start).dot(inward(host));
            let is_beside = along > *tolerance && along < host.length() - tolerance;
            let is_at_room = distance(*here, host) <= *tolerance;
            let is_at_back = (across - host.thickness()).abs() <= *tolerance;
            let to_room = (*there - *here).dot(inward(host)) < 0.0;
            is_level
                && is_beside
                && ((is_at_room && to_room) || (is_inner && is_at_back && !to_room))
        })
    });
    found.map(|(host, _)| host.id.0)
}

/// Which build-up of its group a wall has.
pub(crate) fn built_as(wall: &Wall) -> Option<BuildUp> {
    wall.group.as_ref().and_then(|mark| mark.build_up)
}

/// What a command for walls does with groups.
pub(crate) enum Wanted {
    /// Walls keep what they have.
    Same,
    /// No rules by situation any more.
    None,
    /// The group, and the groups of the drawing with it.
    Group(Box<(Group, DetailGroups)>),
}

impl Wanted {
    pub fn group(&self) -> Option<&Group> {
        match self {
            Self::Group(both) => Some(&both.0),
            _ => None,
        }
    }

    /// The groups go into the drawing in the same step as the walls that use them.
    pub fn store(&self, doc: &mut Doc) {
        if let Self::Group(both) = self {
            doc.details.clone_from(&both.1);
        }
    }
}

/// The build-up of a group that `build_up` names.
pub(crate) fn named_layers<'a>(key: &str, group: &'a Group) -> Option<(&'a Vec<Layer>, BuildUp)> {
    let which = match key {
        "outer" => BuildUp::Outer,
        "inner" => BuildUp::Inner,
        _ => return None,
    };
    Some((group.layers_of(which)?, which))
}

/// The layers that a new wall gets of its group if nobody says which, and what is to be said about that.
pub(crate) fn guessed_layers<'a>(
    plans: &Plans,
    group: &'a Group,
    new: &Wall,
) -> Option<(&'a Vec<Layer>, BuildUp, Option<Message>)> {
    let inner = group.layers_of(BuildUp::Inner);
    let host = inner.and_then(|_| ends_inside(plans, new));
    let (Some(layers), Some(host)) = (inner, host) else {
        let layers = group.layers_of(BuildUp::Outer)?;
        return Some((layers, BuildUp::Outer, None));
    };
    // Nobody needs to hear it at every wall.
    let is_known = walls_of(plans).any(|wall| built_as(wall) == Some(BuildUp::Inner));
    let note = (!is_known).then(|| {
        Message::new(
            format!(
                "The wall ends inside at wall {host}, so it gets the build-up of the inner walls. `build_up=outer` says otherwise."
            ),
            format!(
                "Die Wand endet innen an Wand {host} und bekommt deshalb den Aufbau der Innenwände. „aufbau=außenwand“ sagt es anders."
            ),
        )
    });
    Some((layers, BuildUp::Inner, note))
}

/// The situation at an end of a wall, for choosing among details of the same name.
pub(crate) fn situation_at(plan: &WallPlan, wall: &Wall, at_start: bool) -> Situation {
    let here = if at_start { wall.start } else { wall.end };
    let junctions = frato_wall::junctions(&plan.set).unwrap_or_default();
    let mut own = junctions.iter().filter(|junction| {
        let is_corner = junction.kind == JunctionKind::Corner && junction.runs_through == wall.id;
        is_corner || junction.butts == wall.id
    });
    let near = plan.set.junction_tolerance + wall.thickness();
    let found = own.find(|junction| junction.at.distance(here) <= near);
    found.map_or(Situation::End, |junction| {
        met_at(junction.kind, junction.room_corner)
    })
}

/// What is chosen for one place with this parameter: the outer `None` if nothing is said, the inner one
/// if the usual detail shall do it.
pub(crate) fn chosen(
    groups: &DetailGroups,
    wall: &Wall,
    situations: &[Situation],
    args: &Args,
    param: &str,
) -> Result<Option<Option<Chosen>>, CommandError> {
    let Some(name) = args.text(param) else {
        return Ok(None);
    };
    if is_none(name) {
        return Ok(Some(None));
    }
    let id = wall.id.0;
    let owner = (format!("wall {id}"), format!("Wand {id}"));
    let found = named_detail(groups, (&wall.group, owner), situations, (param, name))?;
    Ok(Some(Some(found)))
}

/// The detail with this name in the group of a wall or a roof, which `owner` names.
pub(crate) fn named_detail(
    groups: &DetailGroups,
    (mark, owner): (&Option<GroupMark>, (String, String)),
    situations: &[Situation],
    (param, name): (&str, &str),
) -> Result<Chosen, CommandError> {
    let mark = mark.as_ref();
    let Some(group) = mark.and_then(|mark| groups.by_id(&mark.id)) else {
        return Err(bad(
            param,
            format!("{} has no group of details to choose from", owner.0),
            format!(
                "{} hat keine Detailgruppe, aus der gewählt werden könnte",
                owner.1
            ),
        ));
    };
    let found = group.find(situations, name).cloned();
    found.ok_or_else(|| {
        let names = situations.iter().flat_map(|situation| group.of(*situation));
        let names: BTreeSet<&str> = names.map(|detail| detail.name.as_str()).collect();
        let names = names.into_iter().collect::<Vec<_>>().join(", ");
        bad(
            param,
            format!("the group {} has here only: {names}", group.name),
            format!("Die Gruppe {} hat hier nur: {names}", group.name),
        )
    })
}

/// Gives the ends of a wall the details that the parameters name.
pub(crate) fn choose_ends(
    plans: &mut Plans,
    groups: &DetailGroups,
    id: WallId,
    args: &Args,
) -> Result<(), CommandError> {
    for (param, at_start) in [("start_detail", true), ("end_detail", false)] {
        if !args.given(param) {
            continue;
        }
        let place = plans_of(plans).find_map(|(_, plan)| Some((plan, plan.wall(id.0)?)));
        let Some((plan, wall)) = place else {
            return Ok(());
        };
        let mut situations = vec![situation_at(plan, wall, at_start)];
        situations.extend(AT_ENDS);
        let Some(own) = chosen(groups, wall, &situations, args, param)? else {
            continue;
        };
        for wall in plans_mut(plans).flat_map(|plan| &mut plan.set.walls) {
            if wall.id == id {
                if at_start {
                    wall.start_detail.clone_from(&own);
                } else {
                    wall.end_detail.clone_from(&own);
                }
            }
        }
    }
    Ok(())
}

/// Gives a window or door the detail that the parameters name.
pub(crate) fn choose_opening(
    plans: &Plans,
    groups: &DetailGroups,
    opening: &mut Opening,
    args: &Args,
) -> Result<(), CommandError> {
    let Some(wall) = walls_of(plans).find(|wall| wall.id == opening.wall) else {
        return Ok(());
    };
    let situation = in_opening(opening);
    if let Some(own) = chosen(groups, wall, &[situation], args, "detail")? {
        opening.detail = own;
    }
    Ok(())
}

impl Session {
    /// The folder for the groups that the user keeps for all drawings. Without one they stay in the
    /// drawing.
    pub fn set_detail_folder(&mut self, folder: Option<PathBuf>) {
        self.profile = Profile::in_folder(folder);
        self.kept_here.clear();
        self.revision += 1;
    }

    /// Whether commands may change what is kept for all drawings, which they may unless this says
    /// otherwise. Returns what was said before.
    pub fn allow_keeping_details(&mut self, is_allowed: bool) -> bool {
        self.profile.allow(is_allowed)
    }

    /// The state of a group that counts: the highest one, but not one that was undone here.
    fn newest(&self, id: &str, language: Language) -> Option<Group> {
        let own = self.history.state().details.by_id(id);
        let kept = self.profile.by_id(id).filter(|kept| {
            let is_undone = self.kept_here.get(id) == Some(&kept.state);
            own.is_none_or(|own| kept.state > own.state && !is_undone)
        });
        let best = kept.or(own);
        // The program may know better than a drawing what it ships.
        let ours = || shipped_by_id(id, language).cloned();
        if let Some(best) = best {
            return if best.state == 0 && is_shipped(id) {
                ours()
            } else {
                Some(best.clone())
            };
        }
        self.catalog.shelf.groups.by_id(id).cloned().or_else(ours)
    }

    /// The group with this name, in the drawing first.
    pub(crate) fn find_group(&self, name: &str, language: Language) -> Option<Group> {
        let own = || self.history.state().details.by_name(name);
        let kept = || self.profile.by_name(without(name, KEPT).unwrap_or(name));
        let ours = || shipped_named(without(name, SHIPPED).unwrap_or(name), language);
        let folder = || {
            self.catalog
                .shelf
                .groups
                .by_name(without(name, FOLDER).unwrap_or(name))
        };
        let id = own()
            .or_else(kept)
            .or_else(folder)
            .or_else(ours)?
            .id
            .clone();
        self.newest(&id, language)
    }

    pub(crate) fn group_named(
        &self,
        name: &str,
        param: &str,
        language: Language,
    ) -> Result<Group, CommandError> {
        self.find_group(name, language).ok_or_else(|| {
            let views = self.group_views();
            let list = |german: bool| {
                let names = views.iter().take(20).map(|view| {
                    if german {
                        view.name.de.as_str()
                    } else {
                        view.name.en.as_str()
                    }
                });
                names.collect::<Vec<_>>().join(", ")
            };
            let name = shorten(name);
            bad(
                param,
                format!(
                    "there is no group of details {name}; there are: {}",
                    list(false)
                ),
                format!(
                    "Es gibt keine Detailgruppe {name}; vorhanden: {}",
                    list(true)
                ),
            )
        })
    }

    /// The group as it is in the drawing, and the groups of the drawing with it.
    pub(crate) fn with_group(&self, group: Group) -> Result<(Group, DetailGroups), CommandError> {
        let mut groups = self.history.state().details.clone();
        if groups.by_id(&group.id).is_none() && groups.groups.len() >= MAX_GROUPS {
            return Err(too_many());
        }
        let group = groups.named(group);
        groups.put(group.clone());
        Ok((group, groups))
    }

    /// What a command for walls or roofs says with `details`. New ones get the chosen group if it says nothing.
    pub(crate) fn wanted_group(
        &mut self,
        args: &Args,
        language: Language,
        is_new: bool,
    ) -> Result<Wanted, CommandError> {
        let group = match args.text("details") {
            Some(name) if is_none(name) => return Ok(Wanted::None),
            Some(name) => {
                self.profile.read();
                Some(self.group_named(name, "details", language)?)
            }
            None if is_new => {
                let chosen = self.history.state().details.chosen.as_deref();
                chosen.and_then(|id| self.newest(id, language))
            }
            None => None,
        };
        match group {
            Some(group) => Ok(Wanted::Group(Box::new(self.with_group(group)?))),
            None => Ok(Wanted::Same),
        }
    }

    /// The group from the settings for a new wall, where neither the command nor the drawing has one. If it is no
    /// longer there, that is said once.
    pub(crate) fn usual_group(
        &mut self,
        language: Language,
    ) -> Result<(Wanted, Option<Message>), CommandError> {
        let name = self.usual.walls.details.clone();
        if name.is_empty() {
            return Ok((Wanted::Same, None));
        }
        self.profile.read();
        if let Some(group) = self.find_group(&name, language) {
            self.told_group = None;
            return Ok((Wanted::Group(Box::new(self.with_group(group)?)), None));
        }
        let is_known = self.told_group.as_ref() == Some(&name);
        let note = (!is_known).then(|| {
            Message::new(
                format!("The group of details {name} from the settings is no longer there. New walls are built with the layers and studs of the settings."),
                format!("Die Detailgruppe {name} aus den Einstellungen gibt es nicht mehr. Neue Wände werden mit Aufbau und Ständern aus den Einstellungen gebaut."),
            )
        });
        self.told_group = Some(name);
        Ok((Wanted::Same, note))
    }

    /// The group of details that is meant with this name, as the views call it.
    pub fn name_of_group(&mut self, name: &str) -> Option<String> {
        self.profile.read();
        let id = self.find_group(name, Language::German)?.id;
        let mut views = self.group_views().into_iter();
        views.find(|view| view.id == id).map(|view| view.name.de)
    }

    /// The group with this id as the views have it.
    pub(crate) fn shown_group(&self, id: &str) -> Option<&Group> {
        let own = self.history.state().details.by_id(id);
        let kept = || self.profile.by_id(id);
        own.or_else(kept)
            .or_else(|| self.catalog.shelf.groups.by_id(id))
            .or_else(|| shipped_by_id(id, Language::German))
    }

    /// All groups: those of the drawing, then the profile, the folder and finally those that ship.
    pub(crate) fn group_views(&self) -> Vec<DetailGroupView> {
        let doc = self.history.state();
        let own = &doc.details;
        let plans = doc.constructions.plans();
        let mut views: Vec<DetailGroupView> = Vec::new();
        for group in &own.groups {
            let kept = self.profile.by_id(&group.id);
            let newer = kept.filter(|kept| kept.state > group.state);
            let mut view = view(group, PLAIN, &plans);
            view.in_drawing = true;
            view.in_profile = kept.is_some();
            view.newer = newer.map(|kept| kept.state);
            view.is_chosen = own.chosen.as_ref() == Some(&group.id);
            views.push(view);
        }
        for group in self.profile.groups() {
            if own.by_id(&group.id).is_none() {
                let is_taken = own.by_name(&group.name).is_some();
                let mut view = view(group, if is_taken { KEPT } else { PLAIN }, &plans);
                view.in_profile = true;
                views.push(view);
            }
        }
        let folder = &self.catalog.shelf.groups;
        for group in &folder.groups {
            if own.by_id(&group.id).is_none() && self.profile.by_id(&group.id).is_none() {
                let taken = own.by_name(&group.name).is_some()
                    || self.profile.by_name(&group.name).is_some();
                let mut row = view(group, if taken { FOLDER } else { PLAIN }, &plans);
                row.in_folder = true;
                row.is_shipped = false;
                views.push(row);
            }
        }
        let is_taken = |name: &str| {
            let kept = || self.profile.by_name(name).is_some();
            own.by_name(name).is_some() || kept() || folder.by_name(name).is_some()
        };
        for group in shipped(Language::German) {
            if folder.by_id(&group.id).is_none()
                && own.by_id(&group.id).is_none()
                && self.profile.by_id(&group.id).is_none()
            {
                let english = shipped_by_id(&group.id, Language::English);
                let is_taken = is_taken(&group.name) || english.is_some_and(|g| is_taken(&g.name));
                let added = if is_taken { SHIPPED } else { PLAIN };
                views.push(view(group, added, &plans));
            }
        }
        views
    }
}

/// The parts of a drawn detail for the window.
fn parts_of(details: &frato_wall::Details) -> Vec<DetailPartView> {
    let drawn = details.drawn.values().next();
    let parts = drawn.into_iter().flat_map(|drawn| {
        let parts = drawn.parts.iter();
        parts.map(move |part| DetailPartView {
            part: part.id,
            name: part.name.clone(),
            held: sentence(drawn, part),
            ways: [Direction::Along, Direction::Up, Direction::Across]
                .map(|way| way_of(drawn, part, way)),
        })
    });
    parts.collect()
}

/// A group for the window. What the program ships is told in both languages.
fn view(group: &Group, added: Text, plans: &Plans) -> DetailGroupView {
    let ours = |language| shipped_by_id(&group.id, language).filter(|_| group.state == 0);
    let en = ours(Language::English).unwrap_or(group);
    let de = ours(Language::German).unwrap_or(group);
    let layers = |which: BuildUp| {
        let line = |group: &Group, language| {
            let layers = group.layers_of(which);
            layers.map(|layers| wall_layers::write(layers, language))
        };
        let en = line(en, Language::English)?;
        Some(Message::new(en, line(de, Language::German)?))
    };
    let (walls, roofs) = (walls_with(plans, group), roofs_with(plans, group));
    let mut details = Vec::new();
    for own in Situation::ALL {
        let title = situation_name(own);
        for (at, (en, de)) in en.of(own).zip(de.of(own)).enumerate() {
            details.push(DetailView {
                situation: situation_key(own),
                title: Message::new(title.en, title.de),
                name: Message::new(en.name.clone(), de.name.clone()),
                is_usual: at == 0,
                params: Value::Object(written(&de.details)),
                parts: parts_of(&de.details),
            });
        }
    }
    DetailGroupView {
        id: group.id.clone(),
        name: Message::new(
            format!("{}{}", en.name, added.en),
            format!("{}{}", de.name, added.de),
        ),
        state: group.state,
        newer: None,
        in_drawing: false,
        in_profile: false,
        in_folder: false,
        is_shipped: is_shipped(&group.id) && group.state == 0,
        is_chosen: false,
        note: Message::new(en.note.clone(), de.note.clone()),
        layers: layers(BuildUp::Outer),
        inner_layers: layers(BuildUp::Inner),
        details,
        walls: walls.all,
        older: walls.older,
        roofs: roofs.all,
        older_roofs: roofs.older,
    }
}
