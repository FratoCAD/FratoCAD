//! The language of the names that the program gives: one for the whole drawing, that of the window. The rules
//! are in `docs/specs/commands.md`, "Language of the names".

use std::collections::BTreeSet;

use frato_command::{Language, Message, plural};
use frato_timber::Model;

use crate::doc::{Doc, PRODUCTION};
use crate::params::Args;
use crate::recipe::{Plans, Recipe};
use crate::session::Session;

/// Whether the command gives names to parts of constructions, or would.
fn gives_names(id: &str) -> bool {
    let kinds = [
        "wall.",
        "roof.",
        "floor.",
        "stair.",
        "canopy.",
        "railing.",
        "timberwall.",
        "windows.",
    ];
    kinds.iter().any(|kind| id.starts_with(kind)) || matches!(id, "joint.brace" | "joint.tongue")
}

/// The language that the names of the drawing have, whatever it is that has them; none if nothing has.
pub(crate) fn present(plans: &Plans) -> Option<Language> {
    plans
        .values()
        .next()
        .map(|planned| planned.recipe.language())
}

impl Doc {
    /// Whether names of parts are on paper, or as good as there.
    fn is_on_paper(&self) -> bool {
        let has_numbers = self
            .numbers
            .get(PRODUCTION)
            .is_some_and(|own| !own.is_empty());
        let mut drawings = self.drawings.iter();
        has_numbers
            || !(self.printed.is_empty() && self.printed_plans.is_empty())
            || drawings.any(|own| own.printed.is_some())
    }
}

impl Session {
    /// Decides in which language the command names things if it is not told. Returns what to say if the
    /// drawing keeps names in another language than that of the window.
    pub(crate) fn choose_language(&mut self, id: &str, args: &mut Args) -> Option<Message> {
        let mut note = None;
        if args.language().is_none() {
            args.spoken = self.spoken;
            let doc = self.history.state();
            if gives_names(id)
                && doc.is_on_paper()
                && let Some(language) = self.spoken
                && let Some(line) = other_language(doc, language)
            {
                args.spoken = None;
                note = (self.told_names != Some(self.drawing())).then_some(line);
            }
        }
        // What is taken away names nothing.
        self.names_in = args.language().filter(|_| !id.ends_with(".delete"));
        note
    }
}

/// Says that the names of the drawing stay as they are, if they are in another language than this one.
fn other_language(doc: &Doc, wanted: Language) -> Option<Message> {
    let mut all = doc.constructions.iter().map(|own| &own.recipe);
    let other = all.find(|recipe| recipe.language() != wanted)?;
    let (en, de) = match other {
        Recipe::Walls(_) => ("walldata", "wanddaten"),
        Recipe::Roof(_) => ("roofdata", "dachdaten"),
        Recipe::Floor(_) => ("floordata", "deckendaten"),
        Recipe::Stair(_) => ("stairdata", "treppendaten"),
        Recipe::Canopy(_) => ("carportdata", "carportdaten"),
        Recipe::Railing(_) => ("guardraildata", "umwehrungsdaten"),
        Recipe::Timberwall(_) => ("timberframedata", "fachwerkdaten"),
        Recipe::Window(_) => ("windowdata", "fensterdaten"),
    };
    let number = other.units().into_iter().next()?;
    let (is_en, is_de, key, sprache) = match wanted {
        Language::German => ("English", "englische", "de", "deutsch"),
        Language::English => ("German", "deutsche", "en", "englisch"),
    };
    Some(Message::new(
        format!(
            "The parts keep {is_en} names, and new ones get them too, because this drawing has part numbers or printed plans. To change all of them: `{en} {number} language={key}`."
        ),
        format!(
            "Die Teile behalten {is_de} Namen, und auch neue bekommen sie, weil es zu dieser Zeichnung schon Positionsnummern oder gedruckte Pläne gibt. Alle umstellen: „{de} {number} sprache={sprache}“."
        ),
    ))
}

/// The language in which parts have their names now, and the parts with the names they had.
pub(crate) type Renamed = (Language, Model);

/// Lets all constructions give their parts names in this language, one for the whole drawing. None if all
/// that were there `before` had that one, or if the command does not say any.
pub(crate) fn speak(
    doc: &Doc,
    plans: &mut Plans,
    before: &Plans,
    language: Option<Language>,
) -> Option<Renamed> {
    let language = language?;
    for planned in plans.values_mut() {
        planned.speak(language);
    }
    let mut before = before.iter().filter(|(id, _)| plans.contains_key(id));
    let is_other = before.any(|(_, planned)| planned.recipe.language() != language);
    is_other.then(|| (language, doc.model.clone()))
}

/// Says that parts have names in another language now, with the first of them, and lets the table of names
/// go on counting for them.
pub(crate) fn say_renamed(doc: &mut Doc, renamed: Option<Renamed>, notes: &mut Vec<Message>) {
    let Some((language, was)) = renamed else {
        return;
    };
    let model = &doc.model;
    let renamed = model.elements().filter_map(|(id, element)| {
        let old = &was.element(id)?.attributes.name;
        let new = &element.attributes.name;
        (old != new).then(|| (id, old.clone(), new.clone()))
    });
    let renamed: Vec<_> = renamed.collect();
    let Some((id, old, _)) = renamed.first() else {
        return;
    };
    let (count, first) = (renamed.len(), model.called(*id));
    let (en, de) = match language {
        Language::English => ("English", "englische"),
        Language::German => ("German", "deutsche"),
    };
    notes.push(Message::new(
        format!(
            "{count} {} {en} names now, for example {first}, before “{old}”. Names given by hand stayed.",
            plural(count, "part has", "parts have")
        ),
        format!(
            "{count} {} jetzt {de} Namen, zum Beispiel {first}, vorher „{old}“. Von Hand vergebene Namen blieben.",
            plural(count, "Teil hat", "Teile haben")
        ),
    ));
    let pairs: BTreeSet<_> = renamed
        .into_iter()
        .map(|(_, old, new)| (old, new))
        .collect();
    let added = doc.names.follow(&pairs);
    if !added.is_empty() {
        let names = added.join(", ");
        notes.push(Message::new(
            format!("The table of names has rows for the new names as well: {names}."),
            format!("Die Namenstabelle hat auch für die neuen Namen Zeilen: {names}."),
        ));
    }
}
