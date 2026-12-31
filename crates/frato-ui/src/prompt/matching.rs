//! The list over the command bar: which commands and values fit what was typed, and choosing one of them.

use frato_command::{
    Choice, CommandSpec, DetailGroupView, Language, Message, ParamKind, ParamSpec, german_name,
};
use serde_json::{Value, json};

use super::run::{Answer, Part, Request, Run, preset_command};
use super::{Cursor, Prompt, Suggestion};
use crate::input;
use crate::snapshot::Snapshot;
use crate::walls::Wall;
use crate::{format, texts};

const SUGGESTIONS: usize = 8;
/// Most parts of the catalogue that are listed for a question. Whoever has more types a word of the name.
const PARTS: usize = 100;

impl Prompt {
    /// Opens the list of all values that the command can still be told, or closes it.
    pub fn list_fields(&mut self, snapshot: &Snapshot, language: Language) {
        if self.close_list() || self.fields("", snapshot, language).is_empty() {
            return;
        }
        let draft = std::mem::take(&mut self.text);
        self.set_text(String::new(), Cursor::End);
        self.browsing = None;
        self.listing = Some(draft);
    }

    /// Returns false if it was not open.
    pub(super) fn close_list(&mut self) -> bool {
        let draft = self.listing.take();
        let is_open = draft.is_some();
        if let Some(draft) = draft {
            self.set_text(draft, Cursor::End);
        }
        is_open
    }

    /// The values whose name begins like this, or a word in it; one that is called just so comes first.
    fn fields(&self, typed: &str, snapshot: &Snapshot, language: Language) -> Vec<Suggestion> {
        let line = self.line_so_far(snapshot, language);
        let of_line = line.as_ref().map(|line| line.spec.id);
        let command = self.run.as_ref().map(|run| run.spec.id).or(of_line);
        let names = |param: &ParamSpec| {
            let short = texts::short_label(param, language);
            let typed = command.and_then(|id| german_name(id, param.name));
            let labels = [param.label.de, param.label.en];
            [
                short,
                typed.unwrap_or(param.name),
                labels[0],
                labels[1],
                param.name,
            ]
        };
        // Enter takes the first one, so a word inside a label never goes before a name.
        let rank = |param: &ParamSpec| {
            let is_same = |name: &str| input::same(texts::split_label(name).0, typed);
            let has = |name: &str| {
                let mut parts = name.split(|c: char| !c.is_alphanumeric());
                parts.any(|part| input::matches_start(part, typed))
            };
            let begins = |name: &str| input::matches_start(name, typed);
            let ranks: [&dyn Fn(&str) -> bool; 3] = [&is_same, &begins, &has];
            let names = names(param);
            ranks
                .iter()
                .position(|fits| names.iter().any(|name| fits(name)))
        };
        let mut found: Vec<(usize, usize)> = Vec::new();
        let mut take = |index: usize, param: &ParamSpec| {
            found.extend(rank(param).map(|rank| (rank, index)));
        };
        if let Some(run) = &self.run {
            for (index, question) in run.questions.iter().enumerate() {
                if run.can_go_to(index) {
                    take(index, &question.param);
                }
            }
        } else if let Some(line) = &line {
            for (index, slot) in line.values() {
                if line.given(index).is_none() {
                    take(index, &slot.param);
                }
            }
        }
        found.sort_by_key(|(rank, _)| *rank);
        let found = found.into_iter().map(|(_, index)| index);
        found.map(Suggestion::Field).collect()
    }

    /// Goes to a value: to its question, or on the line behind its name.
    pub fn open_field(&mut self, index: usize, snapshot: &Snapshot, language: Language) {
        if self.run.is_some() {
            self.close_list();
            self.keep_ticks(language);
            self.go_to(index);
            return;
        }
        let line = self.line_so_far(snapshot, language);
        let Some(name) = line.and_then(|line| line.name_of(index, language)) else {
            return;
        };
        let line = self.listing.as_deref().unwrap_or(&self.text).trim_end();
        self.set_text(format!("{line} {name}="), Cursor::End);
    }

    /// Goes to the marked value of the list, or to the first one.
    pub(super) fn take_field(&mut self, snapshot: &Snapshot, language: Language) {
        let found = self.suggestions(snapshot, language);
        match found.get(self.highlight.unwrap_or(0)) {
            Some(Suggestion::Field(index)) => self.open_field(*index, snapshot, language),
            _ => self.complain(texts::NO_SUCH_VALUE.into()),
        }
    }

    /// Which entry of the list is marked. The best command is marked from the start, because Enter
    /// takes it; a choice only after the arrow keys went there.
    pub fn highlighted(&self) -> Option<usize> {
        if self.run.is_some() && self.listing.is_none() {
            self.highlight
        } else {
            Some(self.highlight.unwrap_or(0))
        }
    }

    /// Up in the list above the bar, or to older commands if there is none. While a question is open,
    /// it puts the offered value into the empty field to be changed.
    pub fn up(&mut self, snapshot: &Snapshot, language: Language) {
        if self.mark_next(false) {
            return;
        }
        let count = self.suggestions(snapshot, language).len();
        if count > 0 {
            self.highlight = Some(self.neighbour(count, self.best_is_last()));
            return;
        }
        if self.listing.is_some() {
            return;
        }
        if let Some(run) = &self.run {
            let offer = run.current().and_then(|question| {
                let value = question.offer.as_ref()?;
                Some(format::typed(question.param.kind, value, language))
            });
            if let Some(text) = offer.filter(|_| self.text.is_empty()) {
                self.set_text(text, Cursor::All);
            }
            return;
        }
        let older = match self.browsing {
            None => self.history.len().checked_sub(1),
            Some(at) => Some(at.saturating_sub(1)),
        };
        if let Some(line) = older.and_then(|at| self.history.get(at)).cloned() {
            if self.browsing.is_none() {
                self.draft = std::mem::take(&mut self.text);
            }
            self.set_text(line, Cursor::End);
            self.browsing = older;
        }
    }

    pub fn down(&mut self, snapshot: &Snapshot, language: Language) {
        if self.mark_next(true) {
            return;
        }
        if let Some(at) = self.browsing {
            let newer = self.history.get(at + 1).cloned();
            self.browsing = newer.is_some().then_some(at + 1);
            let text = newer.unwrap_or_else(|| std::mem::take(&mut self.draft));
            self.set_text(text, Cursor::End);
            return;
        }
        let count = self.suggestions(snapshot, language).len();
        if count > 0 {
            self.highlight = Some(self.neighbour(count, !self.best_is_last()));
        }
    }

    /// Commands stand with the best one next to the bar, choices always in their own order.
    pub fn best_is_last(&self) -> bool {
        self.run.is_none() && !self.list_below && self.listing.is_none()
    }

    fn neighbour(&self, count: usize, further: bool) -> usize {
        match (self.highlighted(), further) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(at), true) => (at + 1).min(count - 1),
            (Some(at), false) => at.saturating_sub(1),
        }
    }

    /// Tab: completes the word, and with every further press the next one that fits. On the empty
    /// field of a question it goes on to the next one.
    pub fn complete(&mut self, snapshot: &Snapshot, language: Language) {
        if self.listing.is_some() {
            self.take_field(snapshot, language);
            return;
        }
        if self.mark_next(true) {
            return;
        }
        if self.has_whole_ticks(language) {
            self.keep_ticks(language);
            let here = self.run.as_ref().map(|run| run.at);
            self.skip(snapshot);
            // Nothing else is open, so the ticks stay to be seen.
            if let Some(run) = self.run.take_if(|run| Some(run.at) == here) {
                let at = run.at;
                self.reopen(run, at);
            }
            return;
        }
        let (typed, chosen) = match self.completing.take() {
            Some((typed, last)) => (typed, last + 1),
            None => (self.text.clone(), self.highlighted().unwrap_or(0)),
        };
        let found = if typed.trim().is_empty() && self.highlight.is_none() {
            Vec::new()
        } else {
            self.matching(&typed, snapshot, language)
        };
        let chosen = chosen % found.len().max(1);
        if let Some(entry) = found.get(chosen) {
            // Of several choices only the last one is still being typed.
            let several = matches!(self.kind(), Some(ParamKind::Choices(_)));
            let last = typed.rfind([',', ';']).filter(|_| several);
            let kept = last.and_then(|at| typed.get(..=at));
            let kept = kept.map_or(String::new(), |kept| format!("{kept} "));
            let text = match entry {
                Suggestion::Unit(place) => self.with_unit(&typed, *place, snapshot, language),
                _ => format!("{kept}{}", completed(entry, snapshot, language)),
            };
            self.set_text(text, Cursor::End);
            self.completing = Some((typed, chosen));
            return;
        }
        if self.text.is_empty() {
            self.skip(snapshot);
        }
    }

    /// What fits the typed text. Commands come with the best one first.
    pub fn suggestions(&self, snapshot: &Snapshot, language: Language) -> Vec<Suggestion> {
        let several = matches!(self.kind(), Some(ParamKind::Choices(_)));
        if self.browsing.is_some() || (self.completing.is_some() && !several) {
            return Vec::new();
        }
        self.matching(&self.text, snapshot, language)
    }

    fn matching(&self, typed: &str, snapshot: &Snapshot, language: Language) -> Vec<Suggestion> {
        if self.listing.is_some() {
            return self.fields(typed.trim(), snapshot, language);
        }
        let Some(run) = &self.run else {
            let typed = typed.trim_start();
            if typed.is_empty() {
                return Vec::new();
            }
            if typed.contains(char::is_whitespace) {
                return self.units(typed, snapshot, language);
            }
            // `3` is a number that came too late, and not the beginning of `3d`.
            if input::number(typed, input::Measure::Length).is_ok() {
                return Vec::new();
            }
            let mut first = Vec::new();
            if snapshot.has_plan {
                first = input::on_plan(&snapshot.specs, typed).0;
            }
            let mut found = search(&snapshot.specs, typed, language);
            // Enter takes the first one.
            first.extend(pasting(typed, snapshot));
            found.retain(|spec| !first.iter().any(|own| own.id == spec.id));
            let found = first.into_iter().chain(found);
            return found
                .take(SUGGESTIONS)
                .map(|spec| Suggestion::Command(spec, input::listed(&spec, typed, language)))
                .collect();
        };
        if let Some(command) = preset_command(run, snapshot) {
            let presets = snapshot.presets.iter().enumerate();
            let presets = presets.filter(|(_, preset)| {
                preset.command == command && input::matches_start(&preset.name, typed.trim())
            });
            return presets
                .map(|(place, _)| Suggestion::Preset(place))
                .collect();
        }
        if input::is_catalog_part(&run.spec, run.current().map(|own| &own.param)) {
            let typed = typed.trim().to_lowercase();
            let parts = snapshot.parts().iter().enumerate();
            let parts = parts.filter(|(_, part)| part.part.to_lowercase().contains(&typed));
            let parts = parts.take(PARTS).map(|(place, _)| Suggestion::Part(place));
            return parts.collect();
        }
        if input::is_saved_view(&run.spec, run.current().map(|own| &own.param)) {
            let typed = typed.trim().to_lowercase();
            let views = snapshot.views.iter().enumerate();
            let views = views.filter(|(_, view)| view.name.to_lowercase().contains(&typed));
            return views.map(|(place, _)| Suggestion::View(place)).collect();
        }
        if input::is_steel_profile(&run.spec, run.current().map(|own| &own.param)) {
            let plain = |text: &str| text.replace(char::is_whitespace, "").to_lowercase();
            let typed = plain(typed);
            let profiles = snapshot.steel_profiles.iter().enumerate();
            let profiles = profiles.filter(|(_, name)| plain(name).contains(&typed));
            return profiles
                .map(|(place, _)| Suggestion::Profile(place))
                .collect();
        }
        if let Some(kind) = input::named_details(&run.spec, run.current().map(|own| &own.param)) {
            return named(run, kind, typed.trim(), snapshot, language);
        }
        let (choices, typed) = match run.current().map(|question| question.param.kind) {
            Some(ParamKind::Choice(choices)) => (choices, typed.trim()),
            Some(ParamKind::Choices(choices)) => {
                // Only what follows the last comma is still being typed.
                let last = typed.rsplit([',', ';']).next().unwrap_or_default().trim();
                let is_whole = choices.iter().any(|choice| {
                    let label = texts::split_label(choice.label.get(language)).0;
                    input::same(label, last)
                });
                (choices, if is_whole { "" } else { last })
            }
            Some(ParamKind::Elements) => return self.units(typed, snapshot, language),
            _ => return Vec::new(),
        };
        let fits = |choice: &Choice| {
            [choice.label.de, choice.label.en, choice.key]
                .iter()
                .any(|name| input::matches_start(name, typed))
        };
        // If nothing fits, all of them are shown, so that one sees what is possible.
        let any = choices.iter().any(fits);
        choices
            .iter()
            .filter(|choice| !any || fits(choice))
            .copied()
            .map(Suggestion::Choice)
            .collect()
    }

    /// The names of walls, windows and so on that begin like the end of what was typed.
    fn units(&self, typed: &str, snapshot: &Snapshot, language: Language) -> Vec<Suggestion> {
        let Some(at) = self.name_begins(typed, snapshot, language) else {
            return Vec::new();
        };
        let name = typed.get(at..).unwrap_or_default().trim();
        let units = snapshot.named_units.iter().enumerate();
        let like: Vec<(usize, &str)> = units
            .filter_map(|(place, unit)| Some((place, unit.name_like(name, language)?)))
            .collect();
        // Nothing to offer once the name is there.
        if like.iter().any(|(_, own)| input::same(own, name)) {
            return Vec::new();
        }
        let like = like.into_iter().take(SUGGESTIONS);
        like.map(|(place, _)| Suggestion::Unit(place)).collect()
    }

    /// Where the name begins that is being typed: in an answer, or behind the word of a command that takes elements,
    /// at the first word from which on everything is the beginning of a name.
    fn name_begins(&self, typed: &str, snapshot: &Snapshot, language: Language) -> Option<usize> {
        let start = if self.run.is_some() {
            0
        } else {
            let (spec, end) = input::command(&snapshot.specs, typed, language)?;
            let is_elements = |param: &ParamSpec| param.kind == ParamKind::Elements;
            spec.params.iter().any(is_elements).then_some(end)?
        };
        let rest = typed.get(start..)?;
        let words = rest.char_indices().filter(|(at, c)| {
            let before = rest.get(..*at).unwrap_or_default();
            let is_first = before.is_empty() || before.ends_with([' ', ',', ';', '=']);
            is_first && !c.is_whitespace()
        });
        let is_name = |at: &usize| {
            let name = rest.get(*at..).unwrap_or_default().trim_end();
            let mut units = snapshot.named_units.iter();
            units.any(|unit| unit.name_like(name, language).is_some())
        };
        let mut words = words.map(|(at, _)| at);
        words.find(is_name).map(|at| start + at)
    }

    /// What was typed, with the name of this unit instead of its beginning.
    fn with_unit(
        &self,
        typed: &str,
        place: usize,
        snapshot: &Snapshot,
        language: Language,
    ) -> String {
        // The list was made without the spaces in front.
        let typed = typed.trim_start();
        let at = self
            .name_begins(typed, snapshot, language)
            .unwrap_or(typed.len());
        let (kept, name) = typed.split_at_checked(at).unwrap_or((typed, ""));
        let unit = snapshot.named_units.get(place);
        let word = unit.and_then(|unit| unit.name_like(name.trim(), language));
        format!("{kept}{}", word.unwrap_or(name))
    }

    /// Takes a clicked suggestion.
    pub fn choose(
        &mut self,
        entry: Suggestion,
        snapshot: &Snapshot,
        language: Language,
    ) -> Option<Request> {
        match entry {
            Suggestion::Command(spec, word) => self.start_by(spec, word, snapshot, language),
            Suggestion::Choice(choice) if matches!(self.kind(), Some(ParamKind::Choices(_))) => {
                self.toggle_choice(&choice, language);
                None
            }
            Suggestion::Field(index) => {
                self.open_field(index, snapshot, language);
                None
            }
            Suggestion::Unit(place) => {
                // More can follow: another name, or the other values.
                let text = self.with_unit(&self.text, place, snapshot, language);
                self.set_text(text, Cursor::End);
                None
            }
            Suggestion::Choice(_)
            | Suggestion::Preset(_)
            | Suggestion::Group(_)
            | Suggestion::Part(_)
            | Suggestion::View(_)
            | Suggestion::Profile(_)
            | Suggestion::Detail(..) => {
                let run = self.run.as_mut()?;
                let question = run.questions.get_mut(run.at)?;
                question.answer = answer_of(entry, snapshot, language);
                self.advance(snapshot)
            }
        }
    }
}

/// The line without its last word.
pub(super) fn shorter<'a>(line: &&'a str) -> Option<&'a str> {
    line.get(..line.rfind(char::is_whitespace)?)
}

pub(super) fn answer_with(choice: &Choice, language: Language) -> Answer {
    let label = texts::split_label(choice.label.get(language)).0;
    Answer::typed(label, json!(choice.key))
}

/// The answer that a clicked or marked suggestion stands for.
pub(super) fn answer_of(
    entry: Suggestion,
    snapshot: &Snapshot,
    language: Language,
) -> Option<Answer> {
    match entry {
        Suggestion::Command(..) | Suggestion::Field(_) | Suggestion::Unit(_) => None,
        Suggestion::Choice(choice) => Some(answer_with(&choice, language)),
        Suggestion::Preset(place) => {
            let name = &snapshot.presets.get(place)?.name;
            Some(Answer::typed(name, json!(name)))
        }
        Suggestion::Group(_)
        | Suggestion::Part(_)
        | Suggestion::View(_)
        | Suggestion::Profile(_)
        | Suggestion::Detail(..) => {
            let name = completed(&entry, snapshot, language);
            Some(Answer::typed(name.clone(), json!(name)))
        }
    }
}

/// The groups of details whose name begins like this, or the details that fit the question. If none
/// does, a new name is being typed, or somebody wants to see what there is.
fn named(
    run: &Run,
    kind: input::Named,
    typed: &str,
    snapshot: &Snapshot,
    language: Language,
) -> Vec<Suggestion> {
    let groups = snapshot.groups.iter().enumerate();
    let fits = |name: &Message| input::matches_start(name.get(language), typed);
    if kind == input::Named::Group {
        let groups = groups.filter(|(_, group)| fits(&group.name));
        return groups.map(|(at, _)| Suggestion::Group(at)).collect();
    }
    let said = |name: &str| {
        let mut questions = run.questions.iter();
        let question = questions.find(|question| question.param.name == name)?;
        question.answer.as_ref()?.value.as_ref()
    };
    let is_wanted = |group: &DetailGroupView| match said("name").and_then(Value::as_str) {
        Some(name) => snapshot
            .group_named(name)
            .is_some_and(|own| own.id == group.id),
        None => {
            let number = |name| said(name).and_then(Value::as_u64);
            if run.spec.id == input::ROOF_DIVIDE {
                let own = number("roof");
                let mut roofs = snapshot.roofs.iter();
                return roofs.any(|roof| {
                    let is_meant = own.is_none_or(|own| own == roof.number);
                    is_meant && roof.group().is_some_and(|mark| mark.id == group.id)
                });
            }
            let own = |wall: &&Wall| Some(wall.id) == number("wall");
            let wall = snapshot.walls.iter().find(own);
            let mark = wall.and_then(|wall| wall.group.as_ref());
            mark.map_or(group.is_chosen, |mark| mark.id == group.id)
        }
    };
    let details = groups.filter(|(_, group)| is_wanted(group));
    let details = details.flat_map(|(at, group)| {
        let details = group.details.iter().enumerate();
        let details = details.filter(|(_, detail)| fits(&detail.name));
        let details = details.filter(|(_, detail)| match said("situation") {
            Some(situation) => situation == detail.situation,
            None if run.spec.id == input::WALL_OPENING => {
                matches!(detail.situation, "window" | "door")
            }
            None if run.spec.id == input::WALL_DIVIDE => detail.situation == "joint",
            None if run.spec.id == input::ROOF_DIVIDE => detail.situation == "roof_joint",
            None if run.spec.id == "detail.draw" => {
                matches!(detail.situation, "corner" | "window" | "door" | "joint")
            }
            None => matches!(detail.situation, "end" | "corner" | "inner_corner" | "tee"),
        });
        details.map(move |(own, _)| Suggestion::Detail(at, own))
    });
    details.collect()
}

fn completed(entry: &Suggestion, snapshot: &Snapshot, language: Language) -> String {
    match entry {
        Suggestion::Preset(place) => {
            let preset = snapshot.presets.get(*place);
            preset.map(|preset| preset.name.clone()).unwrap_or_default()
        }
        Suggestion::Group(place) => {
            let group = snapshot.groups.get(*place);
            let name = group.map(|group| group.name.get(language));
            name.unwrap_or_default().to_owned()
        }
        Suggestion::Part(place) => {
            let part = snapshot.parts().get(*place);
            part.map(|part| part.part.clone()).unwrap_or_default()
        }
        Suggestion::View(place) => {
            let view = snapshot.views.get(*place);
            view.map(|view| view.name.clone()).unwrap_or_default()
        }
        Suggestion::Profile(place) => {
            let name = snapshot.steel_profiles.get(*place);
            name.cloned().unwrap_or_default()
        }
        Suggestion::Detail(place, own) => {
            let group = snapshot.groups.get(*place);
            let detail = group.and_then(|group| group.details.get(*own));
            let name = detail.map(|detail| detail.name.get(language));
            name.unwrap_or_default().to_owned()
        }
        Suggestion::Field(_) | Suggestion::Unit(_) => String::new(),
        Suggestion::Command(spec, word) if spec.params.is_empty() => (*word).to_owned(),
        Suggestion::Command(_, word) => format!("{word} "),
        Suggestion::Choice(choice) => texts::split_label(choice.label.get(language)).0.to_owned(),
    }
}

/// The command of the clipboard if the word means it and there is something in it.
pub(super) fn pasting(typed: &str, snapshot: &Snapshot) -> Option<CommandSpec> {
    let paste = snapshot
        .spec("clipboard.paste")
        .filter(|_| input::is_pasting(typed))?;
    snapshot.blocked(paste).is_none().then_some(*paste)
}

/// Commands that fit what was typed, the best first: the one with exactly this word, which Enter starts, then by word,
/// by label, by the word in the other language or another word people have for it, by description.
pub(crate) fn search(specs: &[CommandSpec], typed: &str, language: Language) -> Vec<CommandSpec> {
    let exact = input::find(specs, typed, language).map(|spec| spec.id);
    let is_exact = |spec: &CommandSpec| Some(spec.id) == exact;
    let found = specs.iter();
    let found = found.filter_map(|spec| {
        let by = found_by(spec, typed, language);
        let by = by.or_else(|| is_exact(spec).then_some(FoundBy::Word))?;
        Some((by, *spec))
    });
    let mut found: Vec<_> = found.collect();
    // `lö` is rather `löschen` than `logo`, and `frei` rather `freistellen` than `freigeben`; but deleting is what
    // people do every day. `de` is rather `decke` than `detailgruppe`: Enter takes the first one.
    let typed_so = typed.to_lowercase();
    let as_typed = |spec: &CommandSpec| {
        let own = spec.word.get(language).to_lowercase();
        own.starts_with(&typed_so) || input::further_begins(spec, &typed_so)
    };
    let is_rare = |spec: &CommandSpec| input::is_final(spec) && spec.id != "edit.delete";
    let is_usual = |spec: &CommandSpec| input::USUAL.contains(&spec.id);
    found.sort_by_key(|(by, spec)| {
        // `tü` is rather `tür` than `tür alle`.
        let is_phrase = input::listed(spec, typed, language).contains(' ');
        let is_liked = (!as_typed(spec), is_phrase, is_rare(spec), !is_usual(spec));
        (!is_exact(spec), *by, is_liked)
    });
    let mut found: Vec<CommandSpec> = found.into_iter().map(|(_, spec)| spec).collect();
    // What people call by just this word stands next to the first one, which Enter takes as before.
    let after = found.split_off(found.len().min(1));
    let (called, others): (Vec<_>, Vec<_>) = after
        .into_iter()
        .partition(|spec| input::is_called(spec, typed));
    found.extend(called.into_iter().chain(others));
    found
}

/// Where the typed beginning of a word stands in what is said of a command, the best place first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum FoundBy {
    Word,
    Label,
    /// A word of the other language, or one that people have for it.
    OtherWord,
    Help,
}

fn found_by(spec: &CommandSpec, typed: &str, language: Language) -> Option<FoundBy> {
    let other = match language {
        Language::English => Language::German,
        Language::German => Language::English,
    };
    let any_word = |text: &str| {
        text.split(|c: char| !c.is_alphanumeric())
            .any(|word| input::matches_start(word, typed))
    };
    if input::matches_start(spec.word.get(language), typed) {
        Some(FoundBy::Word)
    } else if any_word(spec.label.get(language)) {
        Some(FoundBy::Label)
    } else if input::matches_start(spec.word.get(other), typed)
        || input::further_starts(spec, typed)
    {
        Some(FoundBy::OtherWord)
    } else {
        let is_in_help = typed.chars().count() >= 3 && any_word(spec.help.get(language));
        is_in_help.then_some(FoundBy::Help)
    }
}

/// The commands with a word that begins like this, in either language, the best first.
fn begun(specs: &[CommandSpec], typed: &str, language: Language) -> Vec<CommandSpec> {
    let mut found = search(specs, typed, language);
    found.retain(|spec| {
        input::matches_start(spec.word.de, typed)
            || input::matches_start(spec.word.en, typed)
            || input::further_starts(spec, typed)
    });
    found
}

/// Why Enter does not start the marked command after this beginning of a word, if it does not. One letter starts
/// nothing, and what cannot simply be taken back wants three that fit no other command.
pub(super) fn waits_for_more(
    spec: &CommandSpec,
    typed: &str,
    specs: &[CommandSpec],
    language: Language,
) -> Option<Message> {
    if !starts_with(spec, typed, language) {
        return Some(texts::perhaps(typed, spec));
    }
    let letters = typed.chars().count();
    let begun = begun(specs, typed, language);
    let is_enough = if input::is_final(spec) {
        letters >= 3 && begun.len() == 1
    } else {
        letters >= 2
    };
    (!is_enough).then(|| match begun.as_slice() {
        [] => texts::perhaps(typed, spec),
        begun => texts::which_of(typed, begun),
    })
}

/// Whether Enter starts the command after this beginning of a word. What only its description mentions is
/// offered and has to be chosen, and what is final wants a word of its own.
fn starts_with(spec: &CommandSpec, typed: &str, language: Language) -> bool {
    match found_by(spec, typed, language) {
        Some(FoundBy::Word | FoundBy::OtherWord) => true,
        Some(FoundBy::Label) => !input::is_final(spec) || input::further_starts(spec, typed),
        Some(FoundBy::Help) | None => false,
    }
}

/// Writes the answers as one line that runs the same command again.
pub(super) fn line_of(run: &Run, language: Language) -> String {
    let mut words = vec![run.spec.word.get(language).to_owned()];
    // The other way, what is only offered and the values of a joint or a preset need their name.
    let mut named = Vec::new();
    let mut kept = 1;
    // A number alone would be the wall.
    let has_number = input::number_of(&run.spec).is_some();
    for question in run.questions.iter().filter(|question| run.takes(question)) {
        let Some(answer) = question.answer.as_ref().filter(|answer| !answer.implicit) else {
            continue;
        };
        // `kopieren x 625` says it without its way. Only turning needs the word.
        let is_way = |(name, key): (&str, &str)| {
            let is_same = question.param.name == name && answer.value == Some(json!(key));
            is_same && matches!((name, key), ("way", "distance" | "points"))
        };
        let others = |name: &str| run.said(name).filter(|_| name != question.param.name);
        if input::way_with(&run.spec, others).is_some_and(is_way) {
            continue;
        }
        let text = answer.text.trim();
        let is_word = text.chars().all(char::is_alphanumeric);
        let word = match question.param.kind {
            // The point that was active then is not the one that will be.
            kind @ ParamKind::Point if text.is_empty() && answer.value.is_some() => {
                let value = answer.value.as_ref();
                value.map_or_else(String::new, |value| format::typed(kind, value, language))
            }
            // The angle that was offered counts like one that was typed.
            kind @ ParamKind::Angle if text.is_empty() && answer.value.is_some() => {
                let value = answer.value.as_ref();
                value.map_or_else(String::new, |value| format::typed(kind, value, language))
            }
            // The values of these find their place without one.
            _ if text.is_empty() && input::is_moving(&run.spec) => continue,
            _ if text.is_empty() => "_".to_owned(),
            ParamKind::Text if !is_word => format!("\"{}\"", text.replace('"', "")),
            ParamKind::Text | ParamKind::Path => text.to_owned(),
            // `Wand 1, Fenster 2` stays as it is.
            ParamKind::Elements if !input::names_ids(text) => text.to_owned(),
            ParamKind::Elements => {
                let ids = text.split([' ', ',', ';']).filter(|id| !id.is_empty());
                ids.collect::<Vec<_>>().join(",")
            }
            ParamKind::Points => text.to_owned(),
            _ => text.split_whitespace().collect(),
        };
        let left_out = word == "_";
        let is_named = has_number
            || question.way == Some(1)
            || question.part != Part::Command
            || input::is_of_window(&run.spec, question.param.name)
            || input::is_by_the_way(&run.spec, &question.param);
        if is_named {
            named.extend((!left_out).then(|| format!("{}={word}", question.param.name)));
            continue;
        }
        words.push(word);
        if !left_out {
            kept = words.len();
        }
    }
    words.truncate(kept);
    words.append(&mut named);
    words.join(" ")
}
