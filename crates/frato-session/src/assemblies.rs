//! Assemblies ("Baugruppen"): elements that belong together, with a name, a number and a comment.
//! An assembly is part of the document: undone with it, saved with it. An element belongs to at
//! most one assembly; an assembly may hold other assemblies, a few levels deep.
//!
//! Joined parts (`joined.rs`) are assemblies with the flag `joined`: one mechanism serves both.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::rc::Rc;

use frato_command::{
    AssemblyView, Cell, Column, CommandError, CommandGroup, CommandSpec, Fallback, Message,
    ObjectRef, Outcome, ParamKind, ParamSpec, Table,
};
use frato_geom::{DVec3, Frame};
use frato_lists::{
    LENGTH_TOLERANCE, ListTable, Section, Unweighed, glob, identical_twins, symmetries,
};
use frato_timber::ElementId;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::{list_error, nothing_selected, refused};
use crate::doc::{Doc, PRODUCTION, lenient, listed};
use crate::lists::without_weight;
use crate::modules::Module;
use crate::named::AllNamed;
use crate::numbers::identity;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{ELEMENTS, p, spec, t};

/// Most assemblies a drawing may hold.
pub(crate) const MAX_ASSEMBLIES: usize = 1000;
/// Most levels: an assembly in an assembly in an assembly and so on.
pub(crate) const MAX_DEPTH: usize = 4;
/// So many changed numbers are named, the others are counted.
const MOST_NAMED: usize = 10;
/// Longest text before a number, in characters.
const MAX_PREFIX: usize = 10;
/// Longest name or comment, in characters.
const MAX_TEXT: usize = 4_000;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "assembly.create" => session.assembly_create(args),
        "assembly.add" => session.assembly_add(args),
        "assembly.remove" => session.assembly_remove(args),
        "assembly.dissolve" => session.assembly_dissolve(args),
        "assembly.edit" => session.assembly_edit(args),
        "assembly.select" => session.assembly_select(args),
        "assembly.number" => session.assembly_number(args),
        "list.assemblies" => session.list_assemblies(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| match id {
        "assembly.create" | "assembly.remove" if selection && session.selection.is_empty() => {
            Err(nothing_selected())
        }
        "assembly.create" => session.need_elements(),
        _ => Ok(()),
    },
};

const PREFIX: ParamSpec = p(
    "prefix",
    "Text before the number, like B",
    "Text vor der Nummer, zum Beispiel B",
    ParamKind::Text,
    Fallback::Optional,
);

static SPECS: &[CommandSpec] = &[
    spec(
        "assembly.create",
        t("assembly", "baugruppe"),
        t("Make assembly", "Baugruppe bilden"),
        t(
            "Groups the chosen elements into an assembly with a name. Complete assemblies among them become parts of the new one.",
            "Fasst die gewählten Hölzer zu einer Baugruppe mit Namen zusammen. Vollständige Baugruppen darunter werden ihr Teil.",
        ),
        CommandGroup::Edit,
        None,
        &[
            ELEMENTS,
            p("name", "Name", "Name", ParamKind::Text, Fallback::Text("")),
            p(
                "comment",
                "Comment",
                "Bemerkung",
                ParamKind::Text,
                Fallback::Text(""),
            ),
            p(
                "joined",
                "Move together",
                "Gemeinsam bewegen",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
        ],
    ),
    spec(
        "assembly.add",
        t("include", "aufnehmen"),
        t("Add to assembly", "In Baugruppe aufnehmen"),
        t(
            "Takes the chosen elements into an assembly. An element that belongs to another one must leave it first.",
            "Nimmt die gewählten Hölzer in eine Baugruppe auf. Gehört ein Holz schon zu einer anderen, muss es dort erst heraus.",
        ),
        CommandGroup::Edit,
        None,
        &[
            p(
                "assembly",
                "Assembly",
                "Baugruppe",
                ParamKind::Count,
                Fallback::Required,
            ),
            ELEMENTS,
        ],
    ),
    spec(
        "assembly.remove",
        t("exclude", "herausnehmen"),
        t("Take out of assembly", "Aus Baugruppe herausnehmen"),
        t(
            "Takes the chosen elements out of the assembly they belong to. An assembly that is empty then disappears.",
            "Nimmt die gewählten Hölzer aus ihrer Baugruppe heraus. Eine leere Baugruppe verschwindet.",
        ),
        CommandGroup::Edit,
        None,
        &[ELEMENTS],
    ),
    spec(
        "assembly.dissolve",
        t("disband", "auflösen"),
        t("Dissolve assembly", "Baugruppe auflösen"),
        t(
            "Dissolves an assembly. Its elements stay; they pass to the assembly above it, if any. Without a number, the assemblies of the chosen elements are meant.",
            "Löst eine Baugruppe auf. Die Hölzer bleiben; sie gehen an die übergeordnete Baugruppe, falls es eine gibt. Ohne Nummer sind die Baugruppen der gewählten Hölzer gemeint.",
        ),
        CommandGroup::Edit,
        None,
        &[
            p(
                "assembly",
                "Assembly",
                "Baugruppe",
                ParamKind::Count,
                Fallback::Optional,
            ),
            ELEMENTS,
        ],
    ),
    spec(
        "assembly.edit",
        t("assemblydata", "baugruppendaten"),
        t("Change assembly", "Baugruppe ändern"),
        t(
            "Changes the name, number, comment or the joining of an assembly.",
            "Ändert Namen, Nummer, Bemerkung oder die feste Verbindung einer Baugruppe.",
        ),
        CommandGroup::Edit,
        None,
        &[
            p(
                "assembly",
                "Assembly",
                "Baugruppe",
                ParamKind::Count,
                Fallback::Required,
            ),
            p("name", "Name", "Name", ParamKind::Text, Fallback::Optional),
            p(
                "number",
                "Number",
                "Nummer",
                ParamKind::Count,
                Fallback::Optional,
            ),
            PREFIX,
            p(
                "comment",
                "Comment",
                "Bemerkung",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "joined",
                "Move together",
                "Gemeinsam bewegen",
                ParamKind::Flag,
                Fallback::Optional,
            ),
        ],
    ),
    spec(
        "assembly.select",
        t("wholeassembly", "baugruppeganz"),
        t("Select whole assembly", "Ganze Baugruppe wählen"),
        t(
            "Adds all elements of an assembly to the selection. From chosen elements it takes the assembly they belong to, and the next one above if that is already selected.",
            "Nimmt alle Hölzer einer Baugruppe in die Auswahl. Von gewählten Hölzern aus nimmt es ihre Baugruppe, und die nächsthöhere, wenn sie schon gewählt ist.",
        ),
        CommandGroup::Edit,
        None,
        &[
            p(
                "assembly",
                "Assembly",
                "Baugruppe",
                ParamKind::Count,
                Fallback::Optional,
            ),
            ELEMENTS,
        ],
    ),
    spec(
        "assembly.number",
        t("assemblynumbers", "baugruppennummern"),
        t("Number assemblies", "Baugruppen nummerieren"),
        t(
            "Gives assemblies of the same parts in the same position to each other the same number, in whatever direction they stand, and keeps numbers that are still right. Every element of a wall, a floor or a roof has a number of its own and keeps it, unless `renumber` numbers them anew in the order in which they are put up. With `name` only assemblies of that name are numbered. A `prefix` stands before the number, and each prefix has its own row of numbers.",
            "Gibt Baugruppen aus gleichen Teilen in gleicher Lage zueinander dieselbe Nummer, egal in welcher Richtung sie stehen, und behält Nummern, die noch stimmen. Jedes Element einer Wand, einer Decke oder eines Daches hat seine eigene Nummer und behält sie, außer `renumber` nummeriert sie neu in der Reihenfolge, in der gebaut wird. Mit `name` bekommen nur Baugruppen dieses Namens eine Nummer. `prefix` steht vor der Nummer, und jeder solche Text zählt für sich.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "start",
                "First number",
                "Erste Nummer",
                ParamKind::Count,
                Fallback::Number(1.0),
            ),
            p(
                "renumber",
                "Number the elements anew too",
                "Auch die Elemente neu nummerieren",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "name",
                "Only assemblies of this name (* stands for any text)",
                "Nur Baugruppen mit diesem Namen (* steht für beliebigen Text)",
                ParamKind::Text,
                Fallback::Optional,
            ),
            PREFIX,
        ],
    ),
    spec(
        "list.assemblies",
        t("assemblylist", "baugruppenliste"),
        t("Export assembly list", "Baugruppenliste ausgeben"),
        t(
            "Writes the assemblies with their parts, volume and weight as a CSV file, or for Excel (.xlsx) or to print (.pdf) if the name ends so.",
            "Schreibt die Baugruppen mit Teilen, Volumen und Gewicht als CSV-Datei oder, wenn der Name so endet, für Excel (.xlsx) oder zum Drucken (.pdf).",
        ),
        CommandGroup::List,
        None,
        &[p(
            "path",
            "File",
            "Datei",
            ParamKind::Path,
            Fallback::Required,
        )],
    ),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Assembly {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// Stands before the number. Assemblies with another one count for themselves.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prefix: String,
    #[serde(default)]
    pub comment: String,
    /// The members move, copy and are selected together (while the join switch is on).
    #[serde(default)]
    pub joined: bool,
    /// The elements that belong to this assembly directly.
    #[serde(default)]
    pub members: BTreeSet<ElementId>,
    /// The assemblies inside this one.
    #[serde(default)]
    pub children: BTreeSet<u64>,
}

impl Assembly {
    /// A joined group that was made by `edit.join` and has nothing of its own.
    pub fn is_plain(&self) -> bool {
        let has_text = [&self.name, &self.comment, &self.prefix];
        has_text.iter().all(|text| text.is_empty()) && self.number.is_none()
    }

    /// The number as it is written, with what stands before it.
    pub fn label(&self) -> Option<String> {
        let number = self.number.filter(|number| *number > 0)?;
        Some(format!("{}{number}", self.prefix))
    }
}

/// All assemblies of the drawing.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Assemblies {
    items: BTreeMap<u64, Assembly>,
    /// What kept plans name. [`Session::bring`](crate::Session::bring) sets it.
    pub(crate) named: AllNamed,
}

fn owned(element: ElementId, assembly: u64) -> CommandError {
    refused(
        format!(
            "{element} belongs to assembly {assembly} already. Take it out first, or choose all of that assembly."
        ),
        format!(
            "{element} gehört schon zur Baugruppe {assembly}. Erst herausnehmen oder die ganze Baugruppe wählen."
        ),
    )
}

fn too_many() -> CommandError {
    refused(
        format!("A drawing may hold at most {MAX_ASSEMBLIES} assemblies."),
        format!("Eine Zeichnung kann höchstens {MAX_ASSEMBLIES} Baugruppen enthalten."),
    )
}

fn too_deep() -> CommandError {
    refused(
        format!("Assemblies may be nested {MAX_DEPTH} levels deep at most."),
        format!("Baugruppen lassen sich höchstens {MAX_DEPTH} Ebenen tief verschachteln."),
    )
}

pub(crate) fn unknown_assembly(id: u64) -> CommandError {
    refused(
        format!("There is no assembly {id}."),
        format!("Es gibt keine Baugruppe {id}."),
    )
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .take(MAX_TEXT)
        .collect()
}

/// What can stand before a number. A digit at its end would run into the number.
pub(crate) fn prefix_of(text: &str) -> Result<String, CommandError> {
    let text = text.trim();
    let is_long = text.chars().count() > MAX_PREFIX;
    if is_long || text.chars().any(char::is_control) || text.ends_with(|c: char| c.is_numeric()) {
        return Err(bad(
            "prefix",
            format!("takes at most {MAX_PREFIX} characters, and no digit at the end"),
            format!("Höchstens {MAX_PREFIX} Zeichen, am Ende keine Ziffer"),
        ));
    }
    Ok(text.to_owned())
}

impl Assemblies {
    pub fn get(&self, id: u64) -> Option<&Assembly> {
        self.items.get(&id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Assembly> {
        self.items.get_mut(&id)
    }

    /// In id order.
    pub fn iter(&self) -> impl Iterator<Item = &Assembly> {
        self.items.values()
    }

    /// Which assembly holds each element, and which assembly holds each assembly.
    pub fn owners(&self) -> (BTreeMap<ElementId, u64>, BTreeMap<u64, u64>) {
        let mut element_owner = BTreeMap::new();
        let mut parent = BTreeMap::new();
        for assembly in self.items.values() {
            for member in &assembly.members {
                element_owner.insert(*member, assembly.id);
            }
            for child in &assembly.children {
                parent.insert(*child, assembly.id);
            }
        }
        (element_owner, parent)
    }

    /// All elements of the assembly and of those inside it.
    pub fn leaves(&self, id: u64) -> BTreeSet<ElementId> {
        let mut out = BTreeSet::new();
        self.collect(id, 0, &mut out);
        out
    }

    fn collect(&self, id: u64, depth: usize, out: &mut BTreeSet<ElementId>) {
        let Some(assembly) = self.items.get(&id) else {
            return;
        };
        out.extend(assembly.members.iter().copied());
        if depth < MAX_DEPTH {
            for child in &assembly.children {
                self.collect(*child, depth + 1, out);
            }
        }
    }

    /// How many levels the assembly spans, itself included.
    fn height(&self, id: u64, depth: usize) -> usize {
        let below = match self.items.get(&id) {
            Some(assembly) if depth < MAX_DEPTH + 1 => assembly
                .children
                .iter()
                .map(|child| self.height(*child, depth + 1))
                .max()
                .unwrap_or(0),
            _ => 0,
        };
        below + 1
    }

    /// The outermost joined assembly the element is in.
    pub fn top_joined(
        &self,
        element: ElementId,
        owner: &BTreeMap<ElementId, u64>,
        parent: &BTreeMap<u64, u64>,
    ) -> Option<u64> {
        let mut found = None;
        let mut at = owner.get(&element).copied();
        let mut steps = 0;
        while let Some(id) = at {
            if self.items.get(&id).is_some_and(|a| a.joined) {
                found = Some(id);
            }
            at = parent.get(&id).copied();
            steps += 1;
            if steps > MAX_DEPTH + 1 {
                break;
            }
        }
        found
    }

    /// The elements and everything that is joined to them.
    pub fn expand_joined(&self, set: &BTreeSet<ElementId>) -> BTreeSet<ElementId> {
        if self.items.values().all(|a| !a.joined) {
            return set.clone();
        }
        let (owner, parent) = self.owners();
        let mut out = set.clone();
        let mut done = BTreeSet::new();
        for element in set {
            if let Some(top) = self.top_joined(*element, &owner, &parent)
                && done.insert(top)
            {
                out.extend(self.leaves(top));
            }
        }
        out
    }

    fn free_id(&self) -> Result<u64, CommandError> {
        if self.items.len() >= MAX_ASSEMBLIES {
            return Err(too_many());
        }
        (1..)
            .find(|id| !self.items.contains_key(id) && !self.named.has_assembly(*id))
            .ok_or_else(too_many)
    }

    /// Makes an assembly of the elements. Complete assemblies among them become its children.
    pub fn create(
        &mut self,
        elements: &[ElementId],
        name: &str,
        comment: &str,
        joined: bool,
    ) -> Result<u64, CommandError> {
        let chosen: BTreeSet<ElementId> = elements.iter().copied().collect();
        if chosen.is_empty() {
            return Err(nothing_selected());
        }
        let id = self.free_id()?;
        let (owner, parent) = self.owners();
        let covered = |assembly: u64| self.leaves(assembly).is_subset(&chosen);
        let mut members = BTreeSet::new();
        let mut children = BTreeSet::new();
        for element in &chosen {
            let Some(mut top) = owner.get(element).copied() else {
                members.insert(*element);
                continue;
            };
            if !covered(top) {
                return Err(owned(*element, top));
            }
            loop {
                match parent.get(&top).copied() {
                    None => break,
                    Some(up) if covered(up) => top = up,
                    Some(_) => return Err(owned(*element, top)),
                }
            }
            children.insert(top);
        }
        let height = children
            .iter()
            .map(|child| self.height(*child, 1))
            .max()
            .unwrap_or(0);
        if height + 1 > MAX_DEPTH {
            return Err(too_deep());
        }
        self.items.insert(
            id,
            Assembly {
                id,
                name: clean(name),
                number: None,
                prefix: String::new(),
                comment: clean(comment),
                joined,
                members,
                children,
            },
        );
        Ok(id)
    }

    pub fn add(&mut self, id: u64, elements: &[ElementId]) -> Result<(), CommandError> {
        let (owner, _) = self.owners();
        let mut more = Vec::new();
        for element in elements {
            match owner.get(element) {
                Some(other) if *other == id => {}
                Some(other) => return Err(owned(*element, *other)),
                None => more.push(*element),
            }
        }
        let assembly = self
            .items
            .get_mut(&id)
            .ok_or_else(|| unknown_assembly(id))?;
        assembly.members.extend(more);
        Ok(())
    }

    /// Puts `new` into the assembly that `element` is in, if it is in one: a piece cut off a part.
    pub fn join_owner(&mut self, element: ElementId, new: ElementId) {
        let mut owners = self.items.values_mut();
        if let Some(assembly) = owners.find(|a| a.members.contains(&element)) {
            assembly.members.insert(new);
        }
    }

    /// Takes the elements out of their assemblies; the number of those that were in one.
    pub fn remove(&mut self, elements: &[ElementId]) -> usize {
        let mut taken = 0;
        for assembly in self.items.values_mut() {
            for element in elements {
                if assembly.members.remove(element) {
                    taken += 1;
                }
            }
        }
        taken
    }

    /// Takes the assembly apart; what was in it passes to the assembly above it.
    pub fn dissolve(&mut self, id: u64) -> Result<(), CommandError> {
        let gone = self.items.remove(&id).ok_or_else(|| unknown_assembly(id))?;
        let above = self
            .items
            .values_mut()
            .find(|assembly| assembly.children.contains(&id));
        if let Some(above) = above {
            above.children.remove(&id);
            above.members.extend(gone.members);
            above.children.extend(gone.children);
        }
        Ok(())
    }

    /// Copies the assemblies whose elements were all copied, for each copy: `pairs` holds
    /// `(source, copy)`, the first copy of every source, then the second and so on.
    pub fn copy_along(&mut self, pairs: &[(ElementId, ElementId)]) -> Result<(), CommandError> {
        if self.items.is_empty() {
            return Ok(());
        }
        let sources: BTreeSet<ElementId> = pairs.iter().map(|(source, _)| *source).collect();
        let size = sources.len().max(1);
        let covered: BTreeSet<u64> = self
            .items
            .keys()
            .copied()
            .filter(|id| {
                let leaves = self.leaves(*id);
                !leaves.is_empty() && leaves.is_subset(&sources)
            })
            .collect();
        let (_, parent) = self.owners();
        let tops: Vec<u64> = covered
            .iter()
            .copied()
            .filter(|id| parent.get(id).is_none_or(|up| !covered.contains(up)))
            .collect();
        if tops.is_empty() {
            return Ok(());
        }
        for chunk in pairs.chunks(size) {
            let map: BTreeMap<ElementId, ElementId> = chunk.iter().copied().collect();
            for top in &tops {
                self.clone_tree(*top, &map, 0)?;
            }
        }
        Ok(())
    }

    fn clone_tree(
        &mut self,
        id: u64,
        map: &BTreeMap<ElementId, ElementId>,
        depth: usize,
    ) -> Result<u64, CommandError> {
        if depth > MAX_DEPTH {
            return Err(too_deep());
        }
        let source = self
            .items
            .get(&id)
            .cloned()
            .ok_or_else(|| unknown_assembly(id))?;
        let mut children = BTreeSet::new();
        for child in &source.children {
            children.insert(self.clone_tree(*child, map, depth + 1)?);
        }
        let members = source
            .members
            .iter()
            .filter_map(|element| map.get(element).copied())
            .collect();
        let new = self.free_id()?;
        self.items.insert(
            new,
            Assembly {
                id: new,
                number: None,
                members,
                children,
                ..source
            },
        );
        Ok(new)
    }

    /// Puts what is in `other` in the place of what was in the assembly `id`, which keeps its name and number. `other`
    /// is gone then.
    pub fn take_contents(&mut self, id: u64, other: u64) -> Result<(), CommandError> {
        let (_, parent) = self.owners();
        let above = std::iter::successors(Some(id), |at| parent.get(at).copied());
        // The assembly itself counts in both.
        if above.take(MAX_DEPTH + 1).count() + self.height(other, 1) > MAX_DEPTH + 1 {
            return Err(too_deep());
        }
        let new = self.items.remove(&other);
        let new = new.ok_or_else(|| unknown_assembly(other))?;
        let own = self.items.get_mut(&id);
        let own = own.ok_or_else(|| unknown_assembly(id))?;
        own.members = new.members;
        let mut gone = std::mem::replace(&mut own.children, new.children);
        while let Some(child) = gone.pop_first() {
            let child = self.items.remove(&child);
            gone.extend(child.into_iter().flat_map(|child| child.children));
        }
        self.drop_empty();
        Ok(())
    }

    /// Leaves only the assemblies of which all elements are among these, and takes their numbers away.
    pub fn keep_whole(&mut self, elements: &BTreeSet<ElementId>) {
        let ids = self.items.keys().copied();
        let whole = ids.filter(|id| self.leaves(*id).is_subset(elements));
        let whole: BTreeSet<u64> = whole.collect();
        self.items.retain(|id, _| whole.contains(id));
        self.items.values_mut().for_each(|own| own.number = None);
        self.drop_empty();
    }

    /// Takes in the assemblies of another drawing, whose elements have these numbers here.
    pub fn take_in(
        &mut self,
        other: &Self,
        elements: &BTreeMap<ElementId, ElementId>,
    ) -> Result<(), CommandError> {
        let mut ids = BTreeMap::new();
        for source in other.items.values() {
            let id = self.free_id()?;
            ids.insert(source.id, id);
            let members = source.members.iter();
            let members = members.filter_map(|own| elements.get(own).copied());
            let new = Assembly {
                id,
                number: None,
                members: members.collect(),
                children: BTreeSet::new(),
                ..source.clone()
            };
            self.items.insert(id, new);
        }
        for source in other.items.values() {
            let children = source.children.iter();
            let children = children
                .filter_map(|child| ids.get(child).copied())
                .collect();
            let new = ids.get(&source.id).and_then(|id| self.items.get_mut(id));
            if let Some(new) = new {
                new.children = children;
            }
        }
        Ok(())
    }

    /// Forgets elements that are gone, and assemblies that are empty then.
    pub fn prune(&mut self, exists: impl Fn(ElementId) -> bool) {
        if self.items.is_empty() {
            return;
        }
        for assembly in self.items.values_mut() {
            assembly.members.retain(|element| exists(*element));
        }
        self.drop_empty();
    }

    fn drop_empty(&mut self) {
        loop {
            let ids: BTreeSet<u64> = self.items.keys().copied().collect();
            for assembly in self.items.values_mut() {
                assembly.children.retain(|child| ids.contains(child));
            }
            let empty: Vec<u64> = self
                .items
                .values()
                .filter(|a| a.members.is_empty() && a.children.is_empty())
                .map(|a| a.id)
                .collect();
            if empty.is_empty() {
                break;
            }
            for id in empty {
                self.items.remove(&id);
            }
        }
    }

    /// Breaks the links that make a loop or go deeper than allowed.
    fn settle(&mut self) {
        for _ in 0..=self.items.len() + 1 {
            let Some((above, child)) = self.first_fault() else {
                return;
            };
            if let Some(assembly) = self.items.get_mut(&above) {
                assembly.children.remove(&child);
            }
        }
    }

    fn first_fault(&self) -> Option<(u64, u64)> {
        let (_, parent) = self.owners();
        let mut depth: BTreeMap<u64, usize> = BTreeMap::new();
        let mut stack = Vec::new();
        for id in self.items.keys().filter(|id| !parent.contains_key(id)) {
            depth.insert(*id, 1);
            stack.push(*id);
        }
        while let Some(id) = stack.pop() {
            let here = depth.get(&id).copied().unwrap_or(1);
            let Some(assembly) = self.items.get(&id) else {
                continue;
            };
            for child in &assembly.children {
                if here + 1 > MAX_DEPTH {
                    return Some((id, *child));
                }
                depth.insert(*child, here + 1);
                stack.push(*child);
            }
        }
        // What no top reaches hangs in a loop.
        let lost = self.items.keys().find(|id| !depth.contains_key(id))?;
        parent.get(lost).map(|above| (*above, *lost))
    }

    /// Reads the assemblies of a file. Whatever cannot be right is dropped: elements that do not
    /// exist, a second home for an element or an assembly, loops, too deep nesting, empty ones.
    pub fn from_file(value: &Value, exists: impl Fn(ElementId) -> bool) -> Self {
        let mut items = BTreeMap::new();
        for mut assembly in lenient::<Assembly>(value) {
            if assembly.id == 0 || items.contains_key(&assembly.id) {
                continue;
            }
            if items.len() >= MAX_ASSEMBLIES {
                break;
            }
            assembly.name = clean(&assembly.name);
            assembly.comment = clean(&assembly.comment);
            assembly.number = assembly.number.filter(|n| *n > 0);
            assembly.prefix = prefix_of(&assembly.prefix).unwrap_or_default();
            items.insert(assembly.id, assembly);
        }
        let ids: BTreeSet<u64> = items.keys().copied().collect();
        let mut seen = BTreeSet::new();
        let mut claimed = BTreeSet::new();
        for assembly in items.values_mut() {
            assembly
                .members
                .retain(|element| exists(*element) && seen.insert(*element));
            let own = assembly.id;
            assembly
                .children
                .retain(|child| *child != own && ids.contains(child) && claimed.insert(*child));
        }
        let mut all = Self {
            items,
            ..Self::default()
        };
        all.settle();
        all.drop_empty();
        all
    }

    pub fn to_file(&self) -> Value {
        listed(self.items.values())
    }

    /// The assemblies that contain the element, nearest first.
    pub fn ancestors(
        &self,
        element: ElementId,
        owner: &BTreeMap<ElementId, u64>,
        parent: &BTreeMap<u64, u64>,
    ) -> Vec<u64> {
        let mut out = Vec::new();
        let mut at = owner.get(&element).copied();
        while let Some(id) = at {
            out.push(id);
            if out.len() > MAX_DEPTH + 1 {
                break;
            }
            at = parent.get(&id).copied();
        }
        out
    }
}

/// Equal assemblies with the same text before their number.
struct Equal {
    members: Vec<Member>,
    before: String,
    ids: Vec<u64>,
    number: Option<u32>,
}

/// Which numbers that were known already are other ones now. A new text before the number was asked for.
fn say_other_numbers(doc: &Doc, kinds: &[Equal]) -> Option<Message> {
    let changed = kinds.iter().flat_map(|kind| {
        let own = kind.ids.iter().filter_map(|id| doc.assemblies.get(*id));
        let own = own.filter(|own| own.prefix == kind.before && own.number != kind.number);
        own.filter_map(|own| Some((kind.before.as_str(), kind.number?, own.number?)))
    });
    let changed: BTreeSet<(&str, u32, u32)> = changed.collect();
    if changed.is_empty() {
        return None;
    }
    let said = |was: &str, more: &str| {
        let named = changed.iter().take(MOST_NAMED);
        let named = named.map(|(before, now, old)| format!("{before}{now} ({was} {before}{old})"));
        let mut named: Vec<String> = named.collect();
        if changed.len() > MOST_NAMED {
            named.push(format!("{} {more}", changed.len() - MOST_NAMED));
        }
        named.join(", ")
    };
    Some(Message::new(
        format!(
            "Assemblies have other numbers now: {}.",
            said("was", "more")
        ),
        format!(
            "Baugruppen haben jetzt andere Nummern: {}.",
            said("vorher", "weitere")
        ),
    ))
}

/// One element of an assembly as far as equality of assemblies is concerned.
pub(crate) struct Member {
    pub element: ElementId,
    /// Which of the [`Workpieces`] it is.
    pub key: String,
    /// Where the first one of its equals would lie in its place.
    frame: Frame,
    /// The other ways in which that one can lie there and be the same solid, itself among them.
    turns: Turns,
}

/// How a workpiece can be turned without a difference.
type Turns = Rc<[Frame]>;

/// Where one part lies, as another one sees it.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    origin: DVec3,
    x: DVec3,
    y: DVec3,
}

impl Member {
    pub fn seen_from(&self, by: &Frame) -> Place {
        let own = &self.frame;
        Place {
            origin: by.point_to_local(own.origin()),
            x: by.vector_to_local(own.x()),
            y: by.vector_to_local(own.y()),
        }
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// All the frames in which this solid lies in its place.
    pub fn ways(&self) -> impl Iterator<Item = Frame> {
        let ways = self.turns.iter();
        ways.filter_map(|turn| self.frame.compose(turn).ok())
    }

    /// Whether this part, that is at `at`, takes the same room as an equal one at `place`.
    pub fn is_at(&self, at: &Place, place: &Place) -> bool {
        let mut turns = self.turns.iter();
        turns.any(|turn| at.turned(turn).is_at(place))
    }

    /// The place of this part, that is at `at`, with the axes that come nearest to those at `place`.
    pub fn turned_to(&self, at: &Place, place: &Place) -> Place {
        let ways = self.turns.iter().map(|turn| at.turned(turn));
        let best = ways.min_by(|a, b| {
            let is_other = |own: &Place| !own.is_turned_like(place);
            let distance = a.distance(place).total_cmp(&b.distance(place));
            is_other(a).cmp(&is_other(b)).then(distance)
        });
        best.unwrap_or(*at)
    }
}

impl Place {
    /// The same to a hundredth of a millimetre.
    pub fn is_at(&self, other: &Self) -> bool {
        self.distance(other) <= 0.01 && self.is_turned_like(other)
    }

    /// The place of a frame that is given in the one here.
    fn turned(&self, turn: &Frame) -> Self {
        let z = self.x.cross(self.y);
        let way = |v: DVec3| self.x * v.x + self.y * v.y + z * v.z;
        Self {
            origin: self.origin + way(turn.origin()),
            x: way(turn.x()),
            y: way(turn.y()),
        }
    }

    pub fn is_turned_like(&self, other: &Self) -> bool {
        (self.x - other.x).length() <= 1e-6 && (self.y - other.y).length() <= 1e-6
    }

    pub fn distance(&self, other: &Self) -> f64 {
        (self.origin - other.origin).length()
    }
}

/// What each part in an assembly is.
pub(crate) type Workpieces = HashMap<ElementId, Workpiece>;

pub(crate) struct Workpiece {
    /// The same text for equal parts.
    key: String,
    /// The frame of the first of its equals, given in its own one. Nothing if that is the same one.
    first: Option<Frame>,
    turns: Turns,
}

/// Whether two equal parts lie in their frames the same way, but for the tolerances of the parts.
fn lies_like(a: &Frame, b: &Frame) -> bool {
    (a.origin() - b.origin()).length() <= 2.0 * LENGTH_TOLERANCE
        && (a.x() - b.x()).length() <= 1e-3
        && (a.y() - b.y()).length() <= 1e-3
}

/// How far a panel is turned in its plane, in whole degrees below 180: its main direction points both ways.
fn main_direction(turn: &Frame) -> i32 {
    let way = turn.x();
    // The cast is safe: the angle is between -180 and 180 degrees.
    (way.y.atan2(way.x).to_degrees().round() as i32).rem_euclid(180)
}

impl Doc {
    /// The elements of an assembly in the order of their keys, to compare it with others.
    pub(crate) fn members_of(&self, assembly: u64, workpieces: &Workpieces) -> Vec<Member> {
        let mut members = Vec::new();
        let once: Turns = Rc::new([Frame::WORLD]);
        for id in self.assemblies.leaves(assembly) {
            let Some(element) = self.model.element(id) else {
                continue;
            };
            // What has no shape is equal to nothing.
            let known = workpieces.get(&id);
            let frame = known.and_then(|own| element.frame.compose(own.first.as_ref()?).ok());
            members.push(Member {
                element: id,
                key: known.map_or_else(|| format!("#{}", id.0), |own| own.key.clone()),
                frame: frame.unwrap_or(element.frame),
                turns: known.map_or_else(|| once.clone(), |own| own.turns.clone()),
            });
        }
        members.sort_by(|a, b| a.key.cmp(&b.key));
        members
    }
}

/// Equal parts in equal places to each other, to a hundredth of a millimetre, wherever and in whatever direction the
/// two stand. Both are in the order of their keys. A mirror image is no turn, so it is another one.
pub(crate) fn same_assembly(a: &[Member], b: &[Member]) -> bool {
    let is_same = |(m, n): (&Member, &Member)| m.key == n.key;
    if a.len() != b.len() || !a.iter().zip(b).all(is_same) {
        return false;
    }
    // One part of the first lies on one of its equals in the second, and all others have to follow. The fewer equals
    // it has, the less there is to try.
    let alike = a.chunk_by(|m, n| m.key == n.key);
    let Some(from) = alike
        .min_by_key(|alike| alike.len())
        .and_then(|alike| alike.first())
    else {
        return true;
    };
    let onto = b.iter().filter(|other| other.key == from.key);
    // A solid that looks the same from several sides can lie on the other one in as many ways.
    let mut onto = onto.flat_map(Member::ways);
    onto.any(|onto| lies_on(a, from.frame(), b, &onto))
}

/// Whether each part of `a`, seen from `from`, lies where one of `b` lies, seen from `onto`.
fn lies_on(a: &[Member], from: &Frame, b: &[Member], onto: &Frame) -> bool {
    let mut left: Vec<_> = b.iter().map(|own| (own, own.seen_from(onto))).collect();
    a.iter().all(|own| {
        let place = own.seen_from(from);
        let mut others = left.iter();
        let at = others.position(|(other, at)| other.key == own.key && other.is_at(at, &place));
        at.map(|at| left.remove(at)).is_some()
    })
}

impl Session {
    /// Which parts in assemblies are the same workpiece, by the rule of the part numbers. Their group counts too. The
    /// solid counts and not its axes, so one that was drawn from its other end is the same.
    pub(crate) fn workpieces(&self) -> Result<Workpieces, CommandError> {
        let (owner, _) = self.history.state().assemblies.owners();
        let mut inputs = self.inputs_with_aids()?;
        inputs.retain(|part| owner.contains_key(&ElementId(part.id)) && part.validate().is_ok());
        let groups: HashMap<u64, &str> = inputs
            .iter()
            .map(|part| (part.id, part.group.as_str()))
            .collect();
        let mut workpieces = Workpieces::new();
        let kinds = identical_twins(&inputs, &identity()).map_err(list_error)?;
        let parts: HashMap<u64, _> = inputs.iter().map(|part| (part.id, part)).collect();
        for (kind, twins) in kinds.iter().enumerate() {
            let first = twins.first().and_then(|first| parts.get(&first.id));
            let Some(first) = first else { continue };
            let all = symmetries(first, &identity()).map_err(list_error)?;
            // A panel has a main direction. Half a turn leaves it as it is, any other one makes another part of it here.
            let is_panel = matches!(first.section, Section::Panel { .. });
            let is_half = |turn: &&Frame| !is_panel || main_direction(turn) == 0;
            let turns: Turns = all.iter().filter(is_half).copied().collect();
            // Those that lie the same way but for the tolerances of the parts are compared by their own axes.
            let mut ways = vec![(&Frame::WORLD, (None, 0))];
            for twin in twins {
                let mut known = ways.iter();
                let known = known.find(|(way, _)| lies_like(way, &twin.frame));
                let (first, across) = match known {
                    Some((_, first)) => *first,
                    None => {
                        let onto = all.iter().filter_map(|turn| turn.compose(&twin.frame).ok());
                        let onto = onto
                            .map(|onto| (if is_panel { main_direction(&onto) } else { 0 }, onto));
                        let onto = onto.min_by_key(|(across, _)| *across);
                        let (across, onto) = onto.unwrap_or((0, twin.frame));
                        let first = (onto.relative(&Frame::WORLD).ok(), across);
                        ways.push((&twin.frame, first));
                        first
                    }
                };
                let group = groups.get(&twin.id).copied().unwrap_or_default();
                let own = Workpiece {
                    key: format!("{kind}|{across}|{group}"),
                    first,
                    turns: turns.clone(),
                };
                workpieces.insert(ElementId(twin.id), own);
            }
        }
        Ok(workpieces)
    }

    fn assembly_id(&self, args: &Args, name: &str) -> Result<u64, CommandError> {
        let id = need(args.count(name), name)? as u64;
        match self.history.state().assemblies.get(id) {
            Some(_) => Ok(id),
            None => Err(unknown_assembly(id)),
        }
    }

    fn assembly_create(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let name = args.text("name").unwrap_or_default().trim().to_owned();
        let comment = args.text("comment").unwrap_or_default().to_owned();
        let joined = args.flag("joined") == Some(true);
        self.edit(
            Message::new("Make assembly", "Baugruppe bilden"),
            None,
            move |doc, outcome| {
                let id = doc.assemblies.create(&ids, &name, &comment, joined)?;
                outcome.value = json!({ "assembly": id });
                Ok(())
            },
        )
    }

    fn assembly_add(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let id = self.assembly_id(args, "assembly")?;
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        self.edit(
            Message::new("Add to assembly", "In Baugruppe aufnehmen"),
            None,
            move |doc, _| doc.assemblies.add(id, &ids),
        )
    }

    fn assembly_remove(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        self.edit(
            Message::new("Take out of assembly", "Aus Baugruppe herausnehmen"),
            None,
            move |doc, _| {
                if doc.assemblies.remove(&ids) == 0 {
                    return Err(refused(
                        "None of the elements belongs to an assembly.",
                        "Keines der Hölzer gehört zu einer Baugruppe.",
                    ));
                }
                Ok(())
            },
        )
    }

    fn assembly_dissolve(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let chosen: Vec<u64> = if args.count("assembly").is_some() {
            vec![self.assembly_id(args, "assembly")?]
        } else {
            let doc = self.history.state();
            let (owner, _) = doc.assemblies.owners();
            let ids = args.elements("elements").unwrap_or_default();
            let found: BTreeSet<u64> = ids.iter().filter_map(|e| owner.get(e).copied()).collect();
            if found.is_empty() {
                return Err(refused(
                    "None of the elements belongs to an assembly.",
                    "Keines der Hölzer gehört zu einer Baugruppe.",
                ));
            }
            found.into_iter().collect()
        };
        self.edit(
            Message::new("Dissolve assembly", "Baugruppe auflösen"),
            None,
            move |doc, _| {
                for id in chosen {
                    doc.assemblies.dissolve(id)?;
                }
                Ok(())
            },
        )
    }

    fn assembly_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let id = self.assembly_id(args, "assembly")?;
        let name = args.text("name").map(|text| clean(text.trim()));
        let comment = args.text("comment").map(clean);
        let number = args.count("number").and_then(|n| u32::try_from(n).ok());
        let prefix = args.text("prefix").map(prefix_of).transpose()?;
        let joined = args.flag("joined");
        let is_empty = name.is_none() && comment.is_none() && prefix.is_none();
        if is_empty && number.is_none() && joined.is_none() {
            return Err(bad(
                "name",
                "give at least one thing to change",
                "Es fehlt etwas zum Ändern",
            ));
        }
        self.edit(
            Message::new("Change assembly", "Baugruppe ändern"),
            Some(format!("assembly:{id}")),
            move |doc, _| {
                let mut new = number;
                if let Some(prefix) = prefix {
                    if !prefix.is_empty() && doc.elements_by_assembly().contains_key(&id) {
                        return Err(refused(
                            "This is an element of a wall, a floor or a roof. All of them are counted together, without a text before the number.",
                            "Das ist ein Element einer Wand, einer Decke oder eines Daches. Alle zusammen werden durchgezählt, ohne Text vor der Nummer.",
                        ));
                    }
                    let assembly = doc.assemblies.get_mut(id);
                    let assembly = assembly.ok_or_else(|| unknown_assembly(id))?;
                    assembly.prefix = prefix;
                    // Without the text the number may be that of an element.
                    new = new.or(assembly.number);
                }
                if let Some(number) = new {
                    doc.give_number(id, number)?;
                }
                let assembly = doc
                    .assemblies
                    .get_mut(id)
                    .ok_or_else(|| unknown_assembly(id))?;
                if let Some(name) = name {
                    assembly.name = name;
                }
                if let Some(comment) = comment {
                    assembly.comment = comment;
                }
                if let Some(joined) = joined {
                    assembly.joined = joined;
                }
                Ok(())
            },
        )
    }

    fn assembly_select(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let next = {
            let doc = self.history.state();
            let mut next = (*self.selection).clone();
            if args.count("assembly").is_some() {
                let id = self.assembly_id(args, "assembly")?;
                next.extend(doc.assemblies.leaves(id));
            } else {
                let chosen = args.elements("elements").unwrap_or_default();
                if chosen.is_empty() {
                    return Err(nothing_selected());
                }
                let (owner, parent) = doc.assemblies.owners();
                let base: BTreeSet<ElementId> =
                    self.selection.iter().chain(chosen).copied().collect();
                let mut any = false;
                for element in chosen {
                    for id in doc.assemblies.ancestors(*element, &owner, &parent) {
                        any = true;
                        let leaves = doc.assemblies.leaves(id);
                        if !leaves.is_subset(&base) {
                            next.extend(leaves);
                            break;
                        }
                    }
                }
                if !any {
                    return Err(refused(
                        "None of the elements belongs to an assembly.",
                        "Keines der Hölzer gehört zu einer Baugruppe.",
                    ));
                }
            }
            next
        };
        let mut outcome = Outcome::default();
        if next != *self.selection {
            outcome.changed = next
                .symmetric_difference(&self.selection)
                .map(|id| ObjectRef::Element(id.0))
                .collect();
            self.selection.change_to(next);
            self.selection_changed();
        }
        Ok(outcome)
    }

    fn assembly_number(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let start = u32::try_from(need(args.count("start"), "start")?).unwrap_or(1);
        let anew = args.flag("renumber") == Some(true);
        let prefix = args.text("prefix").map(prefix_of).transpose()?;
        let name = args.text("name").filter(|name| !name.trim().is_empty());
        let is_meant = |own: &Assembly| name.is_none_or(|name| glob(name, &own.name));
        let workpieces = self.workpieces()?;
        let doc = self.history.state();
        // Every element has a number of its own, which stays.
        let of_elements = doc.elements_by_assembly();
        let mut kinds: Vec<Equal> = Vec::new();
        let others = doc.assemblies.iter();
        let others = others.filter(|own| !of_elements.contains_key(&own.id));
        let (meant, others): (Vec<_>, Vec<_>) = others.partition(|own| is_meant(own));
        if let Some(name) = name.filter(|_| meant.is_empty()) {
            return Err(refused(
                format!("No assembly is called “{name}”."),
                format!("Keine Baugruppe heißt „{name}“."),
            ));
        }
        for assembly in meant {
            let before = prefix.as_ref().unwrap_or(&assembly.prefix);
            let sig = doc.members_of(assembly.id, &workpieces);
            let is_same =
                |other: &&mut Equal| other.before == *before && same_assembly(&other.members, &sig);
            match kinds.iter_mut().find(is_same) {
                Some(kind) => kind.ids.push(assembly.id),
                None => kinds.push(Equal {
                    members: sig,
                    before: before.clone(),
                    ids: vec![assembly.id],
                    number: None,
                }),
            }
        }
        let of_elements: BTreeSet<u32> = if anew {
            let count = doc.element_numbers.all().count();
            (start..=u32::MAX).take(count).collect()
        } else {
            doc.element_numbers.all().collect()
        };
        // Each text before the numbers has its own row of them. Elements have none.
        let mut used = BTreeMap::from([(String::new(), of_elements)]);
        for other in others {
            let used = used.entry(other.prefix.clone()).or_default();
            used.extend(other.number);
        }
        // A number that all of a group have and nobody else wants stays, unless another text comes before it.
        for Equal {
            before,
            ids,
            number,
            ..
        } in &mut kinds
        {
            let used = used.entry(before.clone()).or_default();
            let numbers: BTreeSet<Option<u32>> = ids
                .iter()
                .map(|id| {
                    let own = doc.assemblies.get(*id);
                    own.filter(|own| own.prefix == *before)?.number
                })
                .collect();
            if numbers.len() == 1
                && let Some(Some(n)) = numbers.iter().next().copied()
                && n >= start
                && used.insert(n)
            {
                *number = Some(n);
            }
        }
        let without = kinds.iter_mut().filter(|kind| kind.number.is_none());
        for Equal { before, number, .. } in without {
            let used = used.entry(before.clone()).or_default();
            let mut next = start;
            while used.contains(&next) {
                next = next.saturating_add(1);
            }
            used.insert(next);
            *number = Some(next);
        }
        let count = kinds.len();
        let others = say_other_numbers(doc, &kinds);
        let numbers = kinds.into_iter().flat_map(|kind| {
            let own = kind.ids.into_iter();
            own.filter_map(move |id| Some((id, kind.before.clone(), kind.number?)))
        });
        let numbers: Vec<(u64, String, u32)> = numbers.collect();
        let mut outcome = self.edit(
            Message::new("Number assemblies", "Baugruppen nummerieren"),
            None,
            move |doc, _| {
                for (id, prefix, number) in numbers {
                    if let Some(assembly) = doc.assemblies.get_mut(id) {
                        assembly.prefix = prefix;
                        assembly.number = Some(number);
                    }
                }
                if anew {
                    doc.renumber_elements(start);
                }
                Ok(())
            },
        )?;
        outcome.value = json!({ "kinds": count });
        outcome.notes.extend(others);
        Ok(outcome)
    }

    fn list_assemblies(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let table = self.build_assembly_list()?;
        let mut table = ListTable::from(&table);
        table.title = Message::new("Assemblies", "Baugruppen");
        let doc = self.history.state().after_change();
        let parts = doc.assemblies.iter();
        let parts: BTreeSet<ElementId> = parts
            .flat_map(|own| doc.assemblies.leaves(own.id))
            .collect();
        let mut unweighed = Unweighed::default();
        for part in self.inputs_of(&doc, PRODUCTION)? {
            if parts.contains(&ElementId(part.id)) {
                unweighed.look_at(&self.materials, part.id, &part.material, 1);
            }
        }
        let lacks = without_weight(&unweighed);
        table.notes.extend(lacks.clone());
        self.write_list(&path, &table, args)?;
        let without_solid = self.weighed_without_solid(&self.without_solid(&parts));
        Ok(Outcome {
            notes: without_solid
                .into_iter()
                .chain(lacks)
                .chain(self.outside_assemblies(None))
                .collect(),
            ..Outcome::default()
        })
    }

    /// The assemblies with their parts, volume and weight; a part is counted where it is a
    /// member, and the totals count the outermost assemblies only.
    pub(crate) fn build_assembly_list(&self) -> Result<Table, CommandError> {
        let doc = self.history.state().after_change();
        let inputs = self.inputs_of(&doc, PRODUCTION)?;
        let materials = &self.materials;
        // Volume in m3 and weight in kg of every production element.
        let mut facts: HashMap<ElementId, (f64, Option<f64>)> = HashMap::new();
        for part in &inputs {
            let mm3 = part.net_volume.unwrap_or_else(|| part.gross_volume());
            let m3 = mm3 * 1e-9;
            let kg = materials.weigh(&part.material).map(|own| own * m3);
            facts.insert(ElementId(part.id), (m3, kg));
        }
        let (_, parent) = doc.assemblies.owners();
        let mut rows = Vec::new();
        // A weight is that of the parts whose density is known; without any there is none.
        let add = |sum: Option<f64>, own: Option<f64>| match (sum, own) {
            (Some(sum), Some(own)) => Some(sum + own),
            (sum, own) => sum.or(own),
        };
        let mut totals = (0_i64, 0.0_f64, None);
        // How many parts of each row have no weight, and of all.
        let (mut unweighed, mut all_unweighed) = (Vec::new(), 0_i64);
        let mut order: Vec<(u64, usize)> = doc
            .assemblies
            .iter()
            .filter(|a| !parent.contains_key(&a.id))
            .map(|a| (a.id, 0))
            .collect();
        order.reverse();
        while let Some((id, level)) = order.pop() {
            let Some(assembly) = doc.assemblies.get(id) else {
                continue;
            };
            order.extend(
                assembly
                    .children
                    .iter()
                    .rev()
                    .map(|child| (*child, level + 1)),
            );
            let mut count = 0_i64;
            let mut volume = 0.0;
            let mut weight = None;
            let mut lacking = 0_i64;
            let mut names: BTreeMap<String, usize> = BTreeMap::new();
            for element in doc.assemblies.leaves(id) {
                let Some((m3, kg)) = facts.get(&element) else {
                    continue;
                };
                count += 1;
                volume += m3;
                weight = add(weight, *kg);
                lacking += i64::from(kg.is_none());
                let name = doc
                    .model
                    .element(element)
                    .map(|e| e.attributes.name.trim().to_owned())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| "-".to_owned());
                *names.entry(name).or_default() += 1;
            }
            if level == 0 {
                totals.0 += count;
                totals.1 += volume;
                totals.2 = add(totals.2, weight);
                all_unweighed += lacking;
            }
            unweighed.push(lacking);
            let content = names
                .iter()
                .map(|(name, n)| format!("{n}x {name}"))
                .collect::<Vec<_>>()
                .join("; ");
            rows.push(vec![
                match (assembly.number, assembly.label()) {
                    (Some(number), _) if assembly.prefix.is_empty() => {
                        Cell::Integer(i64::from(number))
                    }
                    (_, label) => label.map_or(Cell::Empty, Cell::Text),
                },
                Cell::Text(assembly.name.clone()),
                Cell::Text(assembly.comment.clone()),
                Cell::Integer(level as i64),
                Cell::Integer(count),
                Cell::Text(content),
                Cell::Number {
                    value: volume,
                    decimals: 6,
                },
                weight.map_or(Cell::Empty, |value| Cell::Number { value, decimals: 1 }),
            ]);
        }
        let is_partly = totals.2.is_some() && all_unweighed > 0;
        let mut columns = vec![
            column("number", t("Number", "Nummer"), ""),
            column("name", t("Name", "Name"), ""),
            column("comment", t("Comment", "Bemerkung"), ""),
            column("level", t("Level", "Ebene"), ""),
            column("parts", t("Parts", "Teile"), ""),
            column("content", t("Contents", "Inhalt"), ""),
            column("volume", t("Volume", "Volumen"), "m3"),
            column("weight", t("Weight", "Gewicht"), "kg"),
        ];
        let mut totals = vec![
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Integer(totals.0),
            Cell::Empty,
            Cell::Number {
                value: totals.1,
                decimals: 6,
            },
            totals
                .2
                .map_or(Cell::Empty, |value| Cell::Number { value, decimals: 1 }),
        ];
        if is_partly {
            let beside = |count: i64| match count {
                0 => Cell::Empty,
                count => Cell::Integer(count),
            };
            columns.push(column("unweighed", t("Without weight", "Ohne Gewicht"), ""));
            totals.push(beside(all_unweighed));
            for (row, count) in rows.iter_mut().zip(unweighed) {
                row.push(beside(count));
            }
        }
        if rows.is_empty() {
            // Nothing to add up.
            totals.clear();
        }
        Ok(Table {
            columns,
            rows,
            totals,
        })
    }

    /// What the window and the AI interface show.
    pub(crate) fn assembly_views(&self) -> Vec<AssemblyView> {
        let doc: &Doc = self.history.state();
        let (_, parent) = doc.assemblies.owners();
        doc.assemblies
            .iter()
            .map(|a| AssemblyView {
                id: a.id,
                name: a.name.clone(),
                number: a.number,
                prefix: a.prefix.clone(),
                comment: a.comment.clone(),
                joined: a.joined,
                elements: a.members.iter().map(|e| e.0).collect(),
                children: a.children.iter().copied().collect(),
                parent: parent.get(&a.id).copied(),
            })
            .collect()
    }
}

fn column(key: &'static str, label: frato_command::Text, unit: &'static str) -> Column {
    Column { key, label, unit }
}
