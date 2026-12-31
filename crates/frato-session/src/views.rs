//! Saved views ("Ansichten"): a name for what is shown. A view keeps either the elements that were
//! hidden or a filter (by name, group, storey, material or assembly), and a value of the window's own
//! (camera, display mode, work plane) that the session stores and gives back without reading it.
//!
//! Saving a view is a change of the document: undone, saved. Restoring one is not: it changes only
//! what is hidden, which has its own history (`edit.show`), and hands the window's value back in
//! `Outcome.value` for the application to apply.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{
    Among, Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
    ParamSpec, SavedViewView,
};
use frato_timber::ElementId;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::assemblies::Assemblies;
use crate::commands::refused;
use crate::doc::{Doc, lenient, listed};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{choice, p, spec, t};

/// Most saved views in a drawing.
pub(crate) const MAX_VIEWS: usize = 200;
/// Longest name of a view, in characters.
const MAX_NAME: usize = 80;
/// Most bytes of what the window keeps with a view.
pub(crate) const MAX_SCENE: usize = 64 * 1024;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "view.save" => session.view_save(args),
        "view.save_each" => session.view_save_each(args),
        "view.restore" => session.view_restore(args),
        "view.rename" => session.view_rename(args),
        "view.delete" => session.view_delete(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

static FILTERS: [Choice; 8] = [
    choice("hidden", "What is hidden now", "Was jetzt ausgeblendet ist"),
    choice("name", "Elements with this name", "Hölzer mit diesem Namen"),
    choice("group", "Elements of this group", "Hölzer dieser Gruppe"),
    choice(
        "storey",
        "Elements of this storey",
        "Hölzer dieses Geschosses",
    ),
    choice(
        "material",
        "Elements of this material",
        "Hölzer dieses Materials",
    ),
    choice(
        "assembly",
        "Elements of this assembly (name or number)",
        "Hölzer dieser Baugruppe (Name oder Nummer)",
    ),
    choice(
        "all",
        "Several attributes, each has to fit (storey=1; material=C24)",
        "Mehrere Merkmale, jedes muss passen (geschoss=EG; material=C24)",
    ),
    choice(
        "any",
        "Several attributes, one has to fit",
        "Mehrere Merkmale, eines muss passen",
    ),
];

/// What `view.save_each` can go by.
static VALUES: [Choice; 5] = [
    choice("storey", "Storey", "Geschoss"),
    choice("group", "Group", "Gruppe"),
    choice("name", "Name", "Name"),
    choice("material", "Material", "Material"),
    choice("assembly", "Assembly", "Baugruppe"),
];

static MODES: [Choice; 3] = [
    choice("replace", "Only this view", "Nur diese Ansicht"),
    choice("add", "Add to what is visible", "Dazu zum Sichtbaren"),
    choice("camera", "Camera only", "Kamera allein"),
];

static KEEPS: [Choice; 2] = [
    choice("none", "Nothing else", "Nichts sonst"),
    choice(
        "chosen",
        "Chosen parts that are visible",
        "Gewählte Teile, die sichtbar sind",
    ),
];

static SPECS: &[CommandSpec] = &[
    spec(
        "view.save",
        t("keepview", "ansichtmerken"),
        t("Save view", "Ansicht merken"),
        t(
            "Saves what is shown under a name: the elements hidden now, or a filter by name, group, storey, material or assembly. A view of the same name is replaced.",
            "Merkt sich unter einem Namen, was gezeigt wird: die jetzt ausgeblendeten Hölzer oder einen Filter nach Name, Gruppe, Geschoss, Material oder Baugruppe. Eine Ansicht gleichen Namens wird ersetzt.",
        ),
        CommandGroup::Edit,
        None,
        &[
            p("name", "Name", "Name", ParamKind::Text, Fallback::Required),
            p(
                "by",
                "Keep",
                "Merken",
                ParamKind::Choice(&FILTERS),
                Fallback::Text("hidden"),
            ),
            p(
                "text",
                "Text to look for",
                "Gesuchter Text",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "scene",
                "Camera and display (kept as it is)",
                "Kamera und Darstellung (unverändert aufbewahrt)",
                ParamKind::Object,
                Fallback::Optional,
            ),
        ],
    ),
    spec(
        "view.save_each",
        t("viewsby", "ansichtenje"),
        t("A view for each", "Ansichten je"),
        t(
            "Saves a view for every storey, group, name, material or assembly that the elements have, called like it. Views that are there already stay as they are.",
            "Merkt sich eine Ansicht für jedes Geschoss, jede Gruppe, jeden Namen, jedes Material oder jede Baugruppe der Hölzer, unter deren Namen. Ansichten, die es schon gibt, bleiben, wie sie sind.",
        ),
        CommandGroup::Edit,
        None,
        &[p(
            "by",
            "One for each",
            "Eine je",
            ParamKind::Choice(&VALUES),
            Fallback::Text("storey"),
        )],
    ),
    spec(
        "view.restore",
        t("recallview", "ansichtholen"),
        t("Show saved view", "Gemerkte Ansicht zeigen"),
        t(
            "Shows what a saved view shows, alone or besides what is visible, or takes only its camera. The answer holds the camera and display the window kept with it.",
            "Zeigt, was eine gemerkte Ansicht zeigt, allein oder zusätzlich zum Sichtbaren, oder holt nur ihre Kamera. Die Antwort enthält Kamera und Darstellung, die das Fenster dazu aufbewahrt hat.",
        ),
        CommandGroup::Edit,
        None,
        &[
            p("name", "Name", "Name", ParamKind::Text, Fallback::Required),
            p(
                "mode",
                "How",
                "Wie",
                ParamKind::Choice(&MODES),
                Fallback::Text("replace"),
            ),
            p(
                "keep",
                "What stays visible besides",
                "Bleibt zusätzlich sichtbar",
                ParamKind::Choice(&KEEPS),
                Fallback::Text("none"),
            ),
        ],
    ),
    spec(
        "view.delete",
        t("dropview", "ansichtverwerfen"),
        t("Delete saved view", "Gemerkte Ansicht löschen"),
        t(
            "Deletes a saved view. The elements stay as they are.",
            "Löscht eine gemerkte Ansicht. Die Hölzer bleiben unverändert.",
        ),
        CommandGroup::Edit,
        None,
        &[p(
            "name",
            "Name",
            "Name",
            ParamKind::Text,
            Fallback::Required,
        )],
    ),
    spec(
        "view.rename",
        t("renameview", "ansichtumbenennen"),
        t("Rename saved view", "Gemerkte Ansicht umbenennen"),
        t(
            "Gives a saved view another name. What it shows and its place among the views stay.",
            "Gibt einer gemerkten Ansicht einen anderen Namen. Was sie zeigt und ihr Platz unter den Ansichten bleiben.",
        ),
        CommandGroup::Edit,
        None,
        &[
            p("name", "Name", "Name", ParamKind::Text, Fallback::Required),
            p(
                "to",
                "New name",
                "Neuer Name",
                ParamKind::Text,
                Fallback::Required,
            ),
        ],
    ),
];

/// What a view shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Shown {
    /// Everything but these.
    Hidden { hidden: BTreeSet<ElementId> },
    /// Only what matches: `by` is `name`, `group`, `storey`, `material` or `assembly`.
    Filter { by: String, text: String },
}

impl Shown {
    /// Whether both always show the same, whatever is drawn.
    fn is_like(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Filter { by, text }, Self::Filter { by: b, text: t }) => {
                by == b && same_name(text, t)
            }
            _ => self == other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedView {
    /// Shared by history snapshots, but never by a newly created view with a reused name.
    #[serde(skip)]
    identity: Arc<()>,
    pub name: String,
    pub shown: Shown,
    /// Kept for the window, never read here.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub scene: Value,
}

/// The saved views in the order they were saved.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Views {
    items: Vec<SavedView>,
}

fn no_view(name: &str) -> CommandError {
    refused(
        format!("There is no saved view {name}."),
        format!("Es gibt keine gemerkte Ansicht {name}."),
    )
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

pub(crate) fn scene_fits(scene: &Value) -> bool {
    serde_json::to_string(scene).is_ok_and(|text| text.len() <= MAX_SCENE)
}

impl Views {
    pub fn iter(&self) -> impl Iterator<Item = &SavedView> {
        self.items.iter()
    }

    pub fn find(&self, name: &str) -> Option<&SavedView> {
        self.items.iter().find(|view| same_name(&view.name, name))
    }

    /// Adds the view, or replaces the one of the same name.
    pub fn save(&mut self, view: SavedView) -> Result<(), CommandError> {
        let at = self
            .items
            .iter()
            .position(|old| same_name(&old.name, &view.name));
        if let Some(old) = at.and_then(|at| self.items.get_mut(at)) {
            *old = SavedView {
                identity: old.identity.clone(),
                ..view
            };
        } else if self.items.len() >= MAX_VIEWS {
            return Err(refused(
                format!("A drawing may keep {MAX_VIEWS} views at most."),
                format!("Eine Zeichnung kann höchstens {MAX_VIEWS} Ansichten merken."),
            ));
        } else {
            self.items.push(view);
        }
        Ok(())
    }

    /// The names of all, in their order.
    pub fn names(&self) -> Vec<String> {
        self.items.iter().map(|view| view.name.clone()).collect()
    }

    pub fn rename(&mut self, name: &str, to: String) {
        let mut views = self.items.iter_mut();
        if let Some(view) = views.find(|view| same_name(&view.name, name)) {
            view.name = to;
        }
    }

    pub fn delete(&mut self, name: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|view| !same_name(&view.name, name));
        before != self.items.len()
    }

    /// Forgets elements that are gone.
    pub fn prune(&mut self, exists: impl Fn(ElementId) -> bool) {
        for view in &mut self.items {
            if let Shown::Hidden { hidden } = &mut view.shown {
                hidden.retain(|element| exists(*element));
            }
        }
    }

    /// Reads the views of a file; anything that cannot be a view is dropped.
    pub fn from_file(value: &Value, exists: impl Fn(ElementId) -> bool) -> Self {
        let mut views = Self::default();
        for mut view in lenient::<SavedView>(value) {
            view.name = view.name.trim().chars().take(MAX_NAME).collect();
            let known = match &view.shown {
                Shown::Hidden { .. } => true,
                Shown::Filter { by, text } if is_several(by) => conditions(text).is_some(),
                Shown::Filter { by, text } => {
                    let known = ["name", "group", "storey", "material", "assembly"];
                    known.contains(&by.as_str()) && !text.trim().is_empty()
                }
            };
            if view.name.is_empty() || !known || !scene_fits(&view.scene) {
                continue;
            }
            if views.find(&view.name).is_none() && views.items.len() < MAX_VIEWS {
                views.items.push(view);
            }
        }
        views.prune(exists);
        views
    }

    pub fn to_file(&self) -> Value {
        listed(self.items.iter())
    }
}

/// Which saved view a list is about.
pub(crate) const IN_VIEW: ParamSpec = p(
    "view",
    "Only this saved view, by its name",
    "Nur diese gemerkte Ansicht, mit ihrem Namen",
    ParamKind::Text,
    Fallback::Optional,
);

static AMONG: [Choice; 3] = [
    choice("all", "All", "Alle"),
    choice("visible", "Visible", "Sichtbare"),
    choice("selected", "Selected", "Gewählte"),
];

/// Whether a list or a file is about all parts, those that are not hidden or the chosen ones.
pub(crate) const PARTS: ParamSpec = p(
    "parts",
    "Which parts",
    "Welche Teile",
    ParamKind::Choice(&AMONG),
    Fallback::Text("all"),
);

pub(crate) fn among(args: &Args) -> Among {
    match args.choice("parts") {
        Some("visible") => Among::Visible,
        Some("selected") => Among::Selected,
        _ => Among::All,
    }
}

impl Doc {
    /// What a saved view shows (or hides), independent of the current visibility.
    fn view_parts(&self, shown: &Shown, visible: bool) -> BTreeSet<ElementId> {
        let elements = self.model.elements();
        match shown {
            Shown::Hidden { hidden } if !visible => hidden
                .iter()
                .copied()
                .filter(|id| self.contains(*id))
                .collect(),
            Shown::Hidden { hidden } => elements
                .filter_map(|(id, _)| (!hidden.contains(&id)).then_some(id))
                .collect(),
            Shown::Filter { by, text } => {
                let (owner, parent) = self.assemblies.owners();
                elements
                    .filter_map(|(id, element)| {
                        let fits = matches(
                            by,
                            text,
                            id,
                            &element.attributes,
                            &self.assemblies,
                            &owner,
                            &parent,
                        );
                        (fits == visible).then_some(id)
                    })
                    .collect()
            }
        }
    }

    /// What the elements have for `by`, each value once and in order. Of an assembly it is the name of the
    /// outermost one.
    fn values_of(&self, by: &str) -> Vec<String> {
        let (owner, parent) = self.assemblies.owners();
        let mut values = BTreeMap::new();
        for (id, element) in self.model.elements() {
            let attributes = &element.attributes;
            let value = match by {
                "name" => attributes.name.as_str(),
                "group" => attributes.group.as_str(),
                "storey" => attributes.storey.as_str(),
                "material" => attributes.material.as_str(),
                _ => {
                    let above = self.assemblies.ancestors(id, &owner, &parent);
                    let outermost = above.last().and_then(|up| self.assemblies.get(*up));
                    outermost.map_or("", |assembly| assembly.name.as_str())
                }
            };
            let value = value.trim();
            if !value.is_empty() {
                let known = values.entry(value.to_lowercase());
                known.or_insert_with(|| value.to_owned());
            }
        }
        values.into_values().collect()
    }
}

impl Session {
    /// The elements that a storey, a saved view and what is visible or chosen now have in common; none if nothing of it
    /// is said. For a view alone it does not count what is hidden at the moment.
    pub(crate) fn parts_meant(
        &self,
        among: Among,
        storey: Option<&str>,
        view: Option<&str>,
    ) -> Result<Option<BTreeSet<ElementId>>, CommandError> {
        let named = self.parts_of_storey_and_view(storey, view)?;
        if among == Among::Selected && self.selection.is_empty() {
            return Err(refused(
                "Nothing is selected, and `parts` asks for the selected parts only.",
                "Es ist nichts gewählt, und `parts` verlangt nur die gewählten Teile.",
            ));
        }
        let is_meant = |id: &ElementId| match among {
            Among::All => true,
            Among::Visible => self.visibility.belongs(*id),
            Among::Selected => self.selection.contains(id),
        };
        Ok(match (among, named) {
            (Among::All, named) => named,
            (_, Some(named)) => Some(named.into_iter().filter(is_meant).collect()),
            (_, None) => {
                let elements = self.history.state().model.elements().map(|(id, _)| id);
                Some(elements.filter(is_meant).collect())
            }
        })
    }

    fn parts_of_storey_and_view(
        &self,
        storey: Option<&str>,
        view: Option<&str>,
    ) -> Result<Option<BTreeSet<ElementId>>, CommandError> {
        let in_storey = self.parts_of_storey(storey)?;
        let view = view.map(str::trim).filter(|name| !name.is_empty());
        let Some(name) = view else {
            return Ok(in_storey);
        };
        let doc = self.history.state();
        let view = doc.views.find(name).ok_or_else(|| no_view(name))?;
        let mut shown = doc.view_parts(&view.shown, true);
        if let Some(in_storey) = in_storey {
            shown.retain(|id| in_storey.contains(id));
        }
        Ok(Some(shown))
    }

    /// What the window keeps with a saved view, and what it shows.
    pub(crate) fn saved_view(
        &self,
        name: &str,
    ) -> Result<(Value, BTreeSet<ElementId>), CommandError> {
        let doc = self.history.state();
        let view = doc.views.find(name).ok_or_else(|| no_view(name))?;
        Ok((view.scene.clone(), doc.view_parts(&view.shown, true)))
    }

    fn view_name(&self, args: &Args, param: &'static str) -> Result<String, CommandError> {
        let name = need(args.text(param), param)?.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(bad(
                param,
                format!("must be 1 to {MAX_NAME} characters"),
                format!("muss 1 bis {MAX_NAME} Zeichen lang sein"),
            ));
        }
        Ok(name.to_owned())
    }

    fn view_save(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = self.view_name(args, "name")?;
        let by = need(args.choice("by"), "by")?;
        let text = args.text("text").map(|text| text.trim().to_owned());
        // The text belongs to a filter; with `hidden` it is not looked at.
        let shown = if by == "hidden" {
            Shown::Hidden {
                hidden: self.visibility.hidden().clone(),
            }
        } else {
            match text.filter(|text| !text.is_empty()) {
                Some(text) if is_several(by) => Shown::Filter {
                    by: by.to_owned(),
                    text: several_text(&text).ok_or_else(not_several)?,
                },
                Some(text) => Shown::Filter {
                    by: by.to_owned(),
                    text,
                },
                None => {
                    return Err(bad(
                        "text",
                        "a filter needs the text to look for",
                        "Ein Filter braucht den gesuchten Text",
                    ));
                }
            }
        };
        let scene = args
            .object("scene")
            .map_or(Value::Null, |map| Value::Object(map.clone()));
        if !scene_fits(&scene) {
            return Err(bad(
                "scene",
                format!("is larger than {} KiB", MAX_SCENE / 1024),
                format!("ist größer als {} KiB", MAX_SCENE / 1024),
            ));
        }
        let note = self.what_changes(&name, &shown);
        let view = SavedView {
            identity: Arc::new(()),
            name: name.clone(),
            shown,
            scene,
        };
        let is_of_window = by == "hidden";
        let outcome = self.edit(
            Message::new("Save view", "Ansicht merken"),
            None,
            move |doc, outcome| {
                doc.views.save(view)?;
                outcome.value = json!({ "name": name });
                outcome.notes.extend(note);
                Ok(())
            },
        )?;
        if is_of_window {
            // The view has them now.
            self.visibility.keep_guests(|_| false);
        }
        Ok(outcome)
    }

    /// What somebody may not have meant who keeps what is visible now under the name of a view that is there: parts that
    /// did not belong to it, as chosen ones that stayed visible, parts that fall out, and that its filter is gone.
    fn what_changes(&self, name: &str, shown: &Shown) -> Option<Message> {
        let doc = self.history.state();
        let Shown::Hidden { hidden } = shown else {
            return None;
        };
        let before = doc.views.find(name)?;
        let name = &before.name;
        let left_out = doc.view_parts(&before.shown, false);
        let more = match left_out.difference(hidden).count() {
            0 => None,
            1 => Some(Message::new(
                format!("{name} now shows a part that did not belong to it."),
                format!("{name} zeigt jetzt auch ein Teil, das nicht dazugehörte."),
            )),
            more => Some(Message::new(
                format!("{name} now shows {more} parts that did not belong to it."),
                format!("{name} zeigt jetzt auch {more} Teile, die nicht dazugehörten."),
            )),
        };
        let less = match hidden.difference(&left_out).count() {
            0 => None,
            1 => Some(Message::new(
                format!("{name} no longer shows a part that belonged to it."),
                format!("{name} zeigt ein Teil nicht mehr, das dazugehörte."),
            )),
            less => Some(Message::new(
                format!("{name} no longer shows {less} parts that belonged to it."),
                format!("{name} zeigt {less} Teile nicht mehr, die dazugehörten."),
            )),
        };
        let filter = matches!(before.shown, Shown::Filter { .. }).then(|| {
            Message::new(
                format!("{name} went by a filter and now keeps what is hidden."),
                format!(
                    "{name} ging nach einem Filter und merkt sich jetzt, was ausgeblendet ist."
                ),
            )
        });
        let said: Vec<Message> = more.into_iter().chain(less).chain(filter).collect();
        let joined =
            |text: fn(&Message) -> &str| said.iter().map(text).collect::<Vec<_>>().join(" ");
        (!said.is_empty()).then(|| Message::new(joined(|own| &own.en), joined(|own| &own.de)))
    }

    fn view_save_each(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let by = need(args.choice("by"), "by")?;
        let doc = self.history.state();
        let mut new = Vec::new();
        let mut taken = Vec::new();
        for text in doc.values_of(by) {
            let name: String = text.chars().take(MAX_NAME).collect();
            let name = name.trim().to_owned();
            let by = by.to_owned();
            let shown = Shown::Filter { by, text };
            let made = new
                .iter()
                .find(|view: &&SavedView| same_name(&view.name, &name));
            match made.or_else(|| doc.views.find(&name)) {
                None => new.push(SavedView {
                    identity: Arc::new(()),
                    name,
                    shown,
                    scene: Value::Null,
                }),
                Some(there) if there.shown.is_like(&shown) => {}
                Some(_) => taken.push(name),
            }
        }
        let taken = taken.join(", ");
        if new.is_empty() {
            return Err(if taken.is_empty() {
                refused(
                    "There is nothing to make a view of: the elements have no such value, or each has its view already.",
                    "Es gibt nichts, wofür eine Ansicht fehlt: Die Hölzer haben keinen solchen Wert, oder jeder hat schon seine Ansicht.",
                )
            } else {
                refused(
                    format!(
                        "Views with these names are there already and show something else: {taken}."
                    ),
                    format!(
                        "Ansichten mit diesen Namen gibt es schon, und sie zeigen etwas anderes: {taken}."
                    ),
                )
            });
        }
        self.edit(
            Message::new("Save views", "Ansichten merken"),
            None,
            move |doc, outcome| {
                let names: Vec<_> = new.iter().map(|view| view.name.clone()).collect();
                for view in new {
                    doc.views.save(view)?;
                }
                outcome.value = json!({ "views": names });
                if !taken.is_empty() {
                    outcome.notes.push(Message::new(
                        format!("Not made, because a view of the name shows something else: {taken}."),
                        format!("Nicht angelegt, weil eine Ansicht des Namens etwas anderes zeigt: {taken}."),
                    ));
                }
                Ok(())
            },
        )
    }

    fn view_restore(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = self.view_name(args, "name")?;
        let mode = args.choice("mode");
        let doc = self.history.state();
        let view = doc.views.find(&name).ok_or_else(|| no_view(&name))?;
        if mode == Some("camera") {
            if view.scene.is_null() {
                return Err(refused(
                    format!("The view {} keeps no camera.", view.name),
                    format!("Die Ansicht {} hat keine Kamera gemerkt.", view.name),
                ));
            }
            return Ok(Outcome {
                value: json!({ "name": view.name, "mode": "camera", "scene": view.scene }),
                ..Outcome::default()
            });
        }
        let is_added = mode == Some("add");
        let mut hidden = doc.view_parts(&view.shown, false);
        let mut guests = BTreeSet::new();
        if !is_added && args.choice("keep") == Some("chosen") {
            let stays =
                |id: &ElementId| !self.visibility.is_hidden(*id) && self.selection.contains(id);
            (guests, hidden) = hidden.into_iter().partition(stays);
        }
        // Not that one sees them: the section of the view can cut them away.
        let note = match guests.len() {
            0 => None,
            1 => Some(Message::new(
                "1 chosen part is not hidden.",
                "1 gewähltes Teil bleibt eingeblendet.",
            )),
            kept => Some(Message::new(
                format!("{kept} chosen parts are not hidden."),
                format!("{kept} gewählte Teile bleiben eingeblendet."),
            )),
        };
        let scene = if is_added { &Value::Null } else { &view.scene };
        let mode = if is_added { "add" } else { "replace" };
        let answer = json!({ "name": view.name, "mode": mode, "scene": scene });
        let before = self.visibility.hidden().clone();
        let previous_guests = self.visibility.guests().clone();
        if is_added {
            // What is visible stays so, and what is of this view is no guest any more.
            guests = previous_guests.intersection(&hidden).copied().collect();
            hidden.retain(|element| before.contains(element));
        }
        self.visibility.set_with(hidden, guests);
        Ok(Outcome {
            value: answer,
            notes: note.into_iter().collect(),
            ..self.visibility_outcome(&before, &previous_guests)
        })
    }

    fn view_rename(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = self.view_name(args, "name")?;
        let to = self.view_name(args, "to")?;
        let views = &self.history.state().views;
        if views.find(&name).is_none() {
            return Err(no_view(&name));
        }
        // Another way of writing its own name is a new one too.
        if let Some(other) = views.find(&to).filter(|_| !same_name(&name, &to)) {
            return Err(refused(
                format!("There is a saved view {} already.", other.name),
                format!("Es gibt schon eine gemerkte Ansicht {}.", other.name),
            ));
        }
        self.edit(
            Message::new("Rename saved view", "Gemerkte Ansicht umbenennen"),
            None,
            move |doc, outcome| {
                outcome.value = json!({ "name": to });
                doc.views.rename(&name, to);
                Ok(())
            },
        )
    }

    fn view_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = self.view_name(args, "name")?;
        let views = &self.history.state().views;
        let called = views.find(&name).ok_or_else(|| no_view(&name))?;
        let called = called.name.clone();
        self.edit(
            Message::new("Delete saved view", "Gemerkte Ansicht löschen"),
            None,
            move |doc, outcome| {
                doc.views.delete(&name);
                outcome.notes.push(Message::new(
                    format!("The view {called} is deleted. Undo brings it back."),
                    format!("Die Ansicht {called} ist gelöscht. Rückgängig holt sie zurück."),
                ));
                Ok(())
            },
        )
    }

    /// What the window and the AI interface show.
    pub(crate) fn saved_view_list(&self) -> Vec<SavedViewView> {
        self.history
            .state()
            .views
            .iter()
            .map(|view| {
                let (hidden, filter) = match &view.shown {
                    Shown::Hidden { hidden } => (Some(hidden.iter().map(|e| e.0).collect()), None),
                    Shown::Filter { by, text } => (None, Some((by.clone(), text.clone()))),
                };
                SavedViewView {
                    identity: view.identity.clone(),
                    name: view.name.clone(),
                    hidden,
                    filter,
                    scene: view.scene.clone(),
                }
            })
            .collect()
    }
}

/// The attributes a filter can go by, and the words for them in a filter of several.
const ATTRIBUTES: [(&str, &str); 8] = [
    ("name", "name"),
    ("group", "group"),
    ("gruppe", "group"),
    ("storey", "storey"),
    ("geschoss", "storey"),
    ("material", "material"),
    ("assembly", "assembly"),
    ("baugruppe", "assembly"),
];

/// Most conditions that one filter has.
const MAX_CONDITIONS: usize = 20;

fn is_several(by: &str) -> bool {
    matches!(by, "all" | "any")
}

/// The conditions of a filter of several attributes, `storey=1; material=C24`: attribute and value. `None` if one of
/// them is not to be read, or if there are none or too many.
fn conditions(text: &str) -> Option<Vec<(&'static str, &str)>> {
    let parts = text.split(';').map(str::trim);
    let parts = parts.filter(|part| !part.is_empty());
    let read = parts.map(|part| {
        let (word, value) = part.split_once('=')?;
        let word = word.trim().to_lowercase();
        let (_, by) = ATTRIBUTES.iter().find(|(known, _)| *known == word)?;
        Some((*by, value.trim())).filter(|(_, value)| !value.is_empty())
    });
    let read: Option<Vec<_>> = read.take(MAX_CONDITIONS + 1).collect();
    read.filter(|list| (1..=MAX_CONDITIONS).contains(&list.len()))
}

/// The same with one word for each attribute, as it is kept.
fn several_text(text: &str) -> Option<String> {
    let list = conditions(text)?;
    let list = list.iter().map(|(by, value)| format!("{by}={value}"));
    Some(list.collect::<Vec<_>>().join("; "))
}

fn not_several() -> CommandError {
    bad(
        "text",
        format!(
            "needs one to {MAX_CONDITIONS} conditions like `storey=1; material=C24`, with name, group, storey, material or assembly"
        ),
        format!(
            "braucht eine bis {MAX_CONDITIONS} Bedingungen wie „geschoss=EG; material=C24“, mit name, gruppe, geschoss, material oder baugruppe"
        ),
    )
}

/// Whether an element is shown by a filter. Case and spaces at the ends do not matter. For an
/// assembly, the name or the number of the assembly it is in, or of any assembly above it.
pub(crate) fn matches(
    by: &str,
    text: &str,
    id: ElementId,
    attributes: &frato_timber::Attributes,
    assemblies: &Assemblies,
    owner: &std::collections::BTreeMap<ElementId, u64>,
    parent: &std::collections::BTreeMap<u64, u64>,
) -> bool {
    if is_several(by) {
        let list = conditions(text).unwrap_or_default();
        let fits = |(by, text): &(&str, &str)| {
            matches(by, text, id, attributes, assemblies, owner, parent)
        };
        // An attribute that is named more than once has one of these values.
        let has_one = |by: &str| list.iter().any(|one| one.0 == by && fits(one));
        return if by == "any" {
            list.iter().any(fits)
        } else {
            !list.is_empty() && list.iter().all(|(by, _)| has_one(by))
        };
    }
    let wanted = text.trim().to_lowercase();
    let is = |value: &str| value.trim().to_lowercase() == wanted;
    match crate::by_value::text_value(by, attributes) {
        Some(value) => is(value),
        None => assemblies.ancestors(id, owner, parent).iter().any(|up| {
            assemblies
                .get(*up)
                .is_some_and(|a| is(&a.name) || a.label().is_some_and(|label| is(&label)))
        }),
    }
}
