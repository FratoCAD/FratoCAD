use std::ops::Range;

use frato_command::{
    CommandGroup, CommandSpec, Fallback, Language, Message, ParamKind, ParamSpec, former_name,
    german_name, typed_name,
};
use frato_geom::DVec3;
use serde_json::Value;

use super::meant::is_end;
use super::{
    Context, InputError, JOINT_EDIT, LONGEST_INPUT, Measure, PRESET_SAVE, STOCK, THINGS,
    args::{self, Argument},
    command, fold, follows_selection, is_asked, is_bare, is_by_name, is_distance, is_extra,
    is_language, is_spared, is_typed, meant, moving, nearest, number, pair,
    point::is_point,
    said, takes_all, takes_over, takes_stock, told, units,
    value::{
        announces, ids, is_like_name, is_selection, names_choices, names_elements, names_ids,
        names_several,
    },
    way_of,
    ways::{NUMBERS, lists_numbers, way_by, ways},
};
use crate::texts::{self, split_label};

/// The name of a wall or a window has no more words than this behind the first one.
const MOST_WORDS: usize = 30;
/// How many words more than one a choice, or several with commas, can have.
const MOST_WORDS_OF_CHOICE: usize = 12;

/// Something that the command can be told on its line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    pub param: ParamSpec,
    /// A value of the joint that is changed, or one that a preset is to keep, and no parameter of
    /// the command itself.
    pub inner: bool,
}

/// A parameter given on the command line.
#[derive(Debug, Clone, PartialEq)]
pub struct Given {
    /// Its place in [`Line::slots`].
    pub index: usize,
    /// The bytes of the line it was read from.
    pub at: Range<usize>,
    pub value: Value,
    /// The name of the choice, if the word of the command said it already: `fenster` is an opening
    /// of that kind.
    pub by_word: Option<&'static str>,
}

/// A command with the parameters typed after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Line<'a> {
    pub spec: &'a CommandSpec,
    /// The parameters of the command, and behind them those it takes over from another one.
    pub slots: Vec<Slot>,
    pub given: Vec<Given>,
    /// Which of its two [`ways`] the command is told.
    pub way: usize,
    /// The place in the slots of what one more value would be.
    pub next: Option<usize>,
}

impl Line<'_> {
    pub(crate) fn given(&self, index: usize) -> Option<&Given> {
        self.given.iter().find(|given| given.index == index)
    }

    /// What the line says and what it could still say: nothing of the other way, and nothing that is only
    /// offered.
    pub(crate) fn values(&self) -> impl Iterator<Item = (usize, &Slot)> {
        self.slots.iter().enumerate().filter(|(index, slot)| {
            let param = &slot.param;
            let way = way_of(self.spec, param.name).filter(|_| !slot.inner);
            let comes_up = (slot.inner || is_bare(self.spec, param)) && !is_extra(param);
            let is_off =
                !slot.inner && moving::is_off(self.spec, param.name, |name| self.said(name));
            let is_open = comes_up && way.is_none_or(|way| way == self.way) && !is_off;
            self.given(*index).is_some() || is_open
        })
    }

    /// What the line says for this parameter of the command itself.
    fn said(&self, name: &str) -> Option<&Value> {
        said_in(&self.given, &self.slots, name)
    }

    /// Whether it goes as far as to a point, and nobody said from where.
    pub(crate) fn wants_start(&self) -> bool {
        moving::wants_start(self.spec, |name| self.said(name))
    }

    /// How the value is called on a line, in words if there is no doubt which one is meant.
    pub(crate) fn name_of(&self, index: usize, language: Language) -> Option<String> {
        let label = |slot: &Slot| split_label(slot.param.label.get(language)).0;
        let slot = self.slots.get(index)?;
        if language == Language::German && !slot.inner {
            let name = typed_name(self.spec, &slot.param, language);
            if name != slot.param.name {
                return Some(name);
            }
        }
        let word = label(slot);
        let is_plain = word.chars().all(|c| c.is_alphanumeric() || c == ' ');
        let same = self.slots.iter().filter(|slot| label(slot) == word);
        Some(if is_plain && same.count() == 1 {
            word.to_lowercase().replace(' ', "_")
        } else {
            slot.param.name.to_owned()
        })
    }
}

/// Reads a whole line such as `balken 0;0;0 5000;0;0 80 200 name="Pfette"`.
///
/// Values follow the order of the command's parameters. `name=value` sets one out of order, `_`
/// leaves one at its default, `80x200` fills two lengths. Elements are left out while something is
/// selected, unless they are written as `#12`; they are also left out if what is typed can be none.
/// `E12` and `Holz 12` are the element 12 as well, but the text itself where a text has its turn.
/// `schieben @0;0;500` is a distance. A number goes past the choices that it is none of. For words that
/// are meant for another parameter than the next one see [`meant`]. `Wand 1` and other names of the lists are the elements
/// of that wall. A word such as `fenster` stands for
/// `öffnung art=fenster`, see [`FURTHER`](super::FURTHER).
pub fn line<'a>(
    specs: &'a [CommandSpec],
    text: &str,
    context: &Context<'_>,
) -> Result<Line<'a>, InputError> {
    if text.len() > LONGEST_INPUT {
        return Err(InputError::new(
            0..0,
            "This input is too long",
            "Diese Eingabe ist zu lang",
        ));
    }
    let start = text.len() - text.trim_start().len();
    let Some((spec, end)) = command(specs, text, context.language) else {
        let word = text.split_whitespace().next().unwrap_or_default();
        return Err(unknown_word(specs, word, start..start + word.len()));
    };
    let slot = |param: &ParamSpec| Slot {
        param: *param,
        inner: false,
    };
    let mut reader = Reader {
        text,
        specs,
        spec,
        slots: spec.params.iter().map(slot).collect(),
        context: *context,
        given: Vec::new(),
        next: 0,
        way: 0,
    };
    reader.word(start..end);
    let mut asked = spec.params.iter().enumerate();
    let mut asked = asked.by_ref().filter(|(_, param)| is_asked(spec, param));
    let first = asked.next();
    let only = first.filter(|_| asked.next().is_none());
    if let Some((index, param)) = only
        && param.kind == ParamKind::Path
    {
        reader.path(end, index)?;
    } else {
        let arguments = reader.with_whole_names(reader.with_whole_choices(args::split(text, end)?));
        let mut first = reader.first(&arguments);
        if reader.names_units(first) {
            // Many elements, and no pair or number.
            first = "alle";
        }
        reader.way = way_by(spec, first, context.selection.len());
        reader.read(arguments)?;
    }
    reader.name_way(start..end);
    // One more length is one more in stock.
    let stock = reader.given.last().map(|given| given.index);
    let stock = stock.filter(|index| reader.is_stock(*index));
    let next = stock.or_else(|| reader.expected(reader.next, ""));
    let Reader {
        slots,
        mut given,
        way,
        ..
    } = reader;
    given.sort_by_key(|given| given.index);
    Ok(Line {
        spec,
        slots,
        given,
        way,
        next,
    })
}

/// Reads the line of a key and gives it back as it was read. While nothing is selected, a value that stands
/// for the selection is left out, and asked for like the others.
pub(crate) fn line_of_key<'a>(
    specs: &'a [CommandSpec],
    mut text: String,
    context: &Context<'_>,
) -> Result<(String, Line<'a>), InputError> {
    loop {
        let error = match line(specs, &text, context) {
            Ok(line) => return Ok((text, line)),
            Err(error) => error,
        };
        let is_blank = |c: char| c.is_whitespace();
        let before = text.get(..error.at.start).unwrap_or_default();
        let behind = text.get(error.at.end..).unwrap_or_default();
        let told = text.get(error.at.clone()).unwrap_or_default();
        if !context.selection.is_empty() || !is_selection(told.trim()) {
            return Err(error);
        }
        let before = before.rfind(is_blank).and_then(|at| before.get(..at));
        let behind = behind.find(is_blank).and_then(|at| behind.get(at..));
        // It gets shorter every time, so this ends.
        text = format!(
            "{}{}",
            before.unwrap_or_default(),
            behind.unwrap_or_default()
        );
    }
}

/// Whether a key could stand for this line, with something selected or with nothing.
pub(crate) fn is_for_a_key(
    specs: &[CommandSpec],
    text: &str,
    context: &Context<'_>,
) -> Result<(), InputError> {
    let read = |selection| {
        let context = Context {
            selection,
            ..*context
        };
        line_of_key(specs, text.to_owned(), &context).map(|_| ())
    };
    read(&[1]).or_else(|error| read(&[]).map_err(|_| error))
}

/// What was given for this parameter of the command itself.
fn said_in<'v>(given: &'v [Given], slots: &[Slot], name: &str) -> Option<&'v Value> {
    let given = given.iter().find(|given| {
        let slot = slots.get(given.index).filter(|slot| !slot.inner);
        slot.is_some_and(|slot| slot.param.name == name)
    });
    given.map(|given| &given.value)
}

/// `3`, `1-4` or `3,5`, but not `#3`.
fn is_numbers(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit()) && names_ids(text)
}

fn unknown_word(specs: &[CommandSpec], word: &str, at: Range<usize>) -> InputError {
    let near = |language, [open, close]: [&str; 2], or: &str| {
        let words = nearest(specs, word, language).into_iter();
        let words = words.map(|word| format!("{open}{word}{close}"));
        words.collect::<Vec<_>>().join(or)
    };
    let en = near(Language::English, ["“", "”"], " or ");
    let de = near(Language::German, ["„", "“"], " oder ");
    let (en, de) = if en.is_empty() {
        (
            "The word find lists all commands.".to_owned(),
            "Das Wort suchen zeigt alle Befehle.".to_owned(),
        )
    } else {
        (format!("Did you mean {en}?"), format!("Vielleicht {de}?"))
    };
    InputError::new(
        at,
        format!("There is no command “{word}”. {en}"),
        format!("Den Befehl „{word}“ gibt es nicht. {de}"),
    )
}

struct Reader<'a> {
    text: &'a str,
    specs: &'a [CommandSpec],
    spec: &'a CommandSpec,
    slots: Vec<Slot>,
    /// Its reference moves along with the points of the line: `0;0;0 @5000;0;0`.
    context: Context<'a>,
    given: Vec<Given>,
    /// The parameter the next unnamed value belongs to.
    next: usize,
    way: usize,
}

impl<'a> Reader<'a> {
    /// Takes the value that the word of the command says as well.
    fn word(&mut self, at: Range<usize>) {
        if let Some((name, key)) = said(self.spec, self.slice(at.clone())) {
            // “bestand alles” names both the state and the whole drawing, even
            // when only one wall happens to be selected.
            if self.spec.id == "building.mark" && name == "all" {
                self.give_by_word("mark", "existing", at.clone());
            }
            self.give_by_word(name, key, at);
        }
    }

    /// Says which way the values take, if the line does not: `x 625` is a distance.
    fn name_way(&mut self, at: Range<usize>) {
        if let Some((name, key)) = moving::way_with(self.spec, |name| self.said(name)) {
            self.give_by_word(name, key, at);
        }
    }

    fn give_by_word(&mut self, name: &str, key: &'static str, at: Range<usize>) {
        let mut slots = self.slots.iter().enumerate();
        let Some((index, slot)) = slots.find(|(_, slot)| slot.param.name == name) else {
            return;
        };
        let (value, label) = match slot.param.kind {
            ParamKind::Choice(choices) => {
                let Some(choice) = choices.iter().find(|choice| choice.key == key) else {
                    return;
                };
                (Value::from(key), choice.label)
            }
            ParamKind::Flag if key == "yes" => (Value::Bool(true), texts::YES),
            ParamKind::Flag => (Value::Bool(false), texts::NO),
            // A timber that is named by its word: `pfosten` is a beam called Pfosten.
            ParamKind::Text => {
                self.given.push(Given {
                    index,
                    at,
                    value: Value::from(key),
                    by_word: Some(key),
                });
                return;
            }
            // `wenden` tips by 180°, and `wenden 45` by 45°.
            kind @ ParamKind::Angle => {
                if let Ok(value) = super::value(kind, key, &self.context) {
                    self.given.push(Given {
                        index,
                        at,
                        value,
                        by_word: Some(key),
                    });
                }
                return;
            }
            _ => return,
        };
        self.given.push(Given {
            index,
            at,
            value,
            by_word: Some(split_label(label.get(self.context.language)).0),
        });
    }

    /// A path may contain spaces, so it takes the line up to its end, or up to a `name=value` there.
    fn path(&mut self, start: usize, index: usize) -> Result<(), InputError> {
        let mut start = start;
        let mut rest = self.text.get(start..).unwrap_or_default().trim_end();
        while let Some(space) = rest.rfind(char::is_whitespace) {
            let word = start + space + 1;
            let Some((name, _)) = self.slice(word..start + rest.len()).split_once('=') else {
                break;
            };
            let Some(named) = self.beside_path(name, word)? else {
                break;
            };
            self.take(named, word + name.len() + 1..start + rest.len(), true)?;
            rest = rest.get(..space).unwrap_or_default().trim_end();
        }
        // `pfad=haus.frato`, and what else has a name before it. In quotation marks it belongs to the file.
        loop {
            start += rest.len() - rest.trim_start().len();
            rest = rest.trim_start();
            let Some((name, value)) = rest.split_once('=') else {
                break;
            };
            let value_at = start + name.len() + 1;
            let is_file = self.slots.get(index);
            if is_file.is_some_and(|slot| is_called(self.spec, &slot.param, &fold(name.trim_end())))
            {
                (start, rest) = (value_at, value);
                break;
            }
            let Some(named) = self.beside_path(name, start)? else {
                break;
            };
            let length = match value.strip_prefix('"').and_then(|text| text.find('"')) {
                Some(end) => end + 2,
                None => value.find(char::is_whitespace).unwrap_or(value.len()),
            };
            self.take(named, value_at..value_at + length, true)?;
            start = value_at + length;
            rest = value.get(length..).unwrap_or_default();
        }
        let bare = rest.trim().trim_matches('"');
        if !bare.is_empty() {
            let from = start + rest.len() - rest.trim_start().len();
            self.given.push(Given {
                index,
                at: from..start + rest.len(),
                value: Value::from(bare),
                by_word: None,
            });
        }
        Ok(())
    }

    /// The parameter that is called like this, on a line that is about a file. The name stands at `at`. One that was
    /// given already is refused as on any other line, or it would become a part of the name of the file.
    fn beside_path(&self, name: &str, at: usize) -> Result<Option<usize>, InputError> {
        let folded = fold(name);
        let named = self.slots.iter().position(|slot| {
            let is_path = slot.param.kind == ParamKind::Path;
            !is_path && is_typed(&slot.param) && is_called(self.spec, &slot.param, &folded)
        });
        if named.is_some_and(|index| self.is_given(index)) {
            return Err(given_twice(at..at + name.len()));
        }
        Ok(named)
    }

    fn read(&mut self, arguments: Vec<Argument>) -> Result<(), InputError> {
        let mut arguments = arguments.into_iter().peekable();
        while let Some(mut argument) = arguments.next() {
            if let Some(number) = arguments.next_if(|next| self.is_announced(&argument, next)) {
                argument.value.end = number.value.end;
            }
            if self.take_joined(&argument)? {
                continue;
            }
            let index = match argument.name.clone() {
                Some(name) => Some(self.named(name, argument.value.clone())?),
                None => self.positional(&argument)?,
            };
            let Some(index) = index else { continue };
            let word = self.slice(argument.value.clone());
            if argument.name.is_none()
                && let Some(measure) = moving::new_measure(self.spec, word)
            {
                argument.value.start = argument.value.end - measure.len();
            }
            if self.kind(index) == Some(ParamKind::Text)
                && self.slots.len() == 1
                && !argument.quoted
            {
                // Nothing else can be meant by further words: `lagerlängen 6000 13000`.
                while let Some(more) = arguments.next_if(|next| next.name.is_none() && !next.quoted)
                {
                    argument.value.end = more.value.end;
                }
            }
            if self.is_stock(index) && !argument.quoted {
                let is_more = |next: &Argument| {
                    let word = self.slice(next.value.clone());
                    next.name.is_none() && !next.quoted && (is_stock_word(word) || is_times(word))
                };
                while let Some(more) = arguments.next_if(is_more) {
                    argument.value.end = more.value.end;
                }
                self.check_stock(argument.value.clone())?;
                if argument.name.is_none() && self.adds_stock(index, argument.value.clone()) {
                    continue;
                }
            }
            if self.kind(index) == Some(ParamKind::Path) && !argument.quoted {
                // `C:/Meine Listen/holz.csv`: the file goes on up to its ending.
                let word = self.slice(argument.value.clone());
                let mut ahead = arguments.clone();
                let ahead = ahead.by_ref();
                let ahead = ahead.take_while(|next| next.name.is_none() && !next.quoted);
                let more = ahead.map(|next| next.value.end).enumerate();
                let mut more = more.skip_while(|(_, end)| {
                    let upto = self.slice(argument.value.start..*end);
                    !has_list_ending(upto)
                });
                if !has_list_ending(word)
                    && let Some((last, end)) = more.next()
                {
                    argument.value.end = end;
                    arguments.by_ref().take(last + 1).for_each(drop);
                }
            }
            if self.takes_more_ids(index) && !argument.quoted && argument.name.is_none() {
                // `kopfband #2 #3` are two timbers, as `#2,#3`.
                let is_more = |next: &Argument| {
                    let word = self.slice(next.value.clone());
                    next.name.is_none() && !next.quoted && word.starts_with('#') && names_ids(word)
                };
                while let Some(more) = arguments.next_if(is_more) {
                    argument.value.end = more.value.end;
                }
            }
            if self.takes_numbers(index) && !argument.quoted {
                let is_more = |next: &Argument| {
                    next.name.is_none()
                        && !next.quoted
                        && is_numbers(self.slice(next.value.clone()))
                };
                while let Some(more) = arguments.next_if(is_more) {
                    argument.value.end = more.value.end;
                }
            }
            if self.kind(index) == Some(ParamKind::Keys) && !argument.quoted {
                // Numbers go on with numbers: `pläne=1 2`. Behind the keys of things those are the next value.
                let is_number = is_numbers(self.slice(argument.value.clone()));
                let is_key = |next: &Argument| {
                    let text = self.slice(next.value.clone());
                    let goes_on = if is_number {
                        is_numbers(text)
                    } else {
                        text.contains('/') || text.starts_with(char::is_alphabetic)
                    };
                    next.name.is_none() && !next.quoted && goes_on
                };
                while let Some(more) = arguments.next_if(is_key) {
                    argument.value.end = more.value.end;
                }
            }
            if self.kind(index) == Some(ParamKind::Points) {
                // A list of points goes on as long as points follow.
                let is_point = |next: &Argument| {
                    let text = self.text.get(next.value.clone()).unwrap_or_default();
                    next.name.is_none() && is_point(text)
                };
                while let Some(more) = arguments.next_if(is_point) {
                    argument.value.end = more.value.end;
                }
            }
            self.take(index, argument.value, argument.name.is_some())?;
        }
        Ok(())
    }

    /// Takes a direction or a measure and what is joined to it, `l-625`. Returns false if it is something else.
    fn take_joined(&mut self, argument: &Argument) -> Result<bool, InputError> {
        let at = argument.value.clone();
        let word = self.slice(at.clone());
        if argument.name.is_some() || argument.quoted || self.names_units(word) {
            return Ok(false);
        }
        let joined = moving::joined(self.spec, word, |name| self.said(name));
        let Some(([letters, numbers], letter)) = joined else {
            return Ok(false);
        };
        let number = at.start + letter;
        for (name, at) in [(letters, at.start..number), (numbers, number..at.end)] {
            let mut slots = self.slots.iter();
            if let Some(index) = slots.position(|slot| slot.param.name == name) {
                self.take(index, at, false)?;
            }
        }
        Ok(true)
    }

    /// Makes one argument of the words of a choice such as `von vorn`, as the command offers it.
    fn with_whole_choices(&self, arguments: Vec<Argument>) -> Vec<Argument> {
        let is_whole = |name: Option<&str>, text: &str| {
            self.slots.iter().any(|slot| {
                let is_meant =
                    name.is_none_or(|name| is_called(self.spec, &slot.param, &fold(name)));
                match slot.param.kind {
                    ParamKind::Choice(choices) | ParamKind::Choices(choices) if is_meant => {
                        names_choices(choices, text)
                    }
                    _ => false,
                }
            })
        };
        let mut whole = Vec::with_capacity(arguments.len());
        let mut rest = arguments.as_slice();
        while let [first, more @ ..] = rest {
            let mut joined = first.clone();
            let is_free = |next: &&Argument| next.name.is_none() && !next.quoted;
            let ends = more.iter().take(MOST_WORDS_OF_CHOICE).take_while(is_free);
            let ends: Vec<usize> = ends.map(|next| next.value.end).collect();
            let name = first.name.clone().map(|name| self.slice(name));
            let reads = |end: usize| is_whole(name, self.slice(first.value.start..end));
            let last = ends.iter().rposition(|end| reads(*end));
            let last = last.filter(|_| !first.quoted && !reads(first.value.end));
            let taken = last.map_or(0, |last| last + 1);
            if let Some(end) = last.and_then(|last| ends.get(last)) {
                joined.value.end = *end;
            }
            whole.push(joined);
            rest = more.get(taken..).unwrap_or_default();
        }
        whole
    }

    /// Makes one argument of the words of a name such as `Wand 1`, where the command takes elements.
    fn with_whole_names(&self, arguments: Vec<Argument>) -> Vec<Argument> {
        let is_elements = |slot: &&Slot| slot.param.kind == ParamKind::Elements;
        if !self.slots.iter().any(|slot| is_elements(&slot)) {
            return arguments;
        }
        let is_choice = |word: &str| {
            let choices = self.slots.iter().flat_map(|slot| match slot.param.kind {
                ParamKind::Choice(choices) | ParamKind::Choices(choices) => choices,
                _ => &[],
            });
            choices.into_iter().any(|choice| {
                let labels = [choice.label.de, choice.label.en].map(|label| split_label(label).0);
                labels
                    .into_iter()
                    .chain([choice.key])
                    .any(|own| fold(own) == fold(word))
            })
        };
        let mut whole = Vec::with_capacity(arguments.len());
        let mut rest = arguments.as_slice();
        while let [first, more @ ..] = rest {
            rest = more;
            let is_for_elements = first.name.clone().is_none_or(|name| {
                let name = fold(self.slice(name));
                let mut slots = self.slots.iter().filter(is_elements);
                slots.any(|slot| {
                    names(&slot.param).iter().any(|own| own.starts_with(&name))
                        || is_short_name(self.spec, &slot.param, &name)
                })
            });
            let mut joined = first.clone();
            let word = self.slice(first.value.clone());
            if is_for_elements && !first.quoted && !(first.name.is_none() && is_choice(word)) {
                let is_free = |next: &&Argument| next.name.is_none() && !next.quoted;
                let ends = more.iter().take(MOST_WORDS).take_while(is_free);
                let ends: Vec<usize> = ends.map(|next| next.value.end).collect();
                let upto = |end: &usize| self.slice(first.value.start..*end);
                let known = |end: &usize| units::is_all_known(upto(end), self.context.units);
                let begun = |end: &usize| units::begins_with_unit(upto(end), self.context.units);
                // Where a text has its turn, its words stay apart as those of any other text.
                let is_meant = |end: &usize| first.name.is_some() || self.names_units(upto(end));
                // The longest name counts: `Wand 1 / 2` and not `Wand 1`.
                let more_words = ends.iter().rposition(known).or_else(|| {
                    let is_whole = begun(&first.value.end);
                    if is_whole {
                        None
                    } else {
                        ends.iter().position(begun)
                    }
                });
                if let Some(last) = more_words
                    && let Some(end) = ends.get(last).filter(|end| is_meant(end))
                {
                    joined.value.end = *end;
                    rest = more.get(last + 1..).unwrap_or_default();
                }
            }
            whole.push(joined);
        }
        whole
    }

    /// Whether the text is the name of something, or of several, whose elements the command can take now.
    fn names_units(&self, text: &str) -> bool {
        if !units::begins_with_unit(text, self.context.units) {
            return false;
        }
        let asked = self.expected(self.next, "");
        let asked = asked.and_then(|index| self.slots.get(index));
        match asked.map(|slot| slot.param) {
            None => true,
            // As with `Holz 8`, which can be a name as well.
            Some(param) if matches!(param.kind, ParamKind::Text | ParamKind::Path) => false,
            Some(param) if param.kind == ParamKind::Elements => true,
            Some(param) => told(self.specs, self.spec, &param, text, &self.context).is_err(),
        }
    }

    /// The first value, if it has no name: `#8`, or `Holz 8`.
    fn first(&self, arguments: &[Argument]) -> &'a str {
        let Some(first) = arguments.first().filter(|first| first.name.is_none()) else {
            return "";
        };
        let number = arguments.get(1);
        let number = number.filter(|number| self.is_announced(first, number));
        self.slice(first.value.start..number.unwrap_or(first).value.end)
    }

    /// Whether the two are one value: `Holz` and `8`.
    fn is_announced(&self, word: &Argument, number: &Argument) -> bool {
        if [word, number]
            .iter()
            .any(|part| part.name.is_some() || part.quoted)
        {
            return false;
        }
        let both = self.slice(word.value.start..number.value.end);
        let asked = self.expected(self.next, both);
        let asked = asked.and_then(|index| self.kind(index));
        let [word, number] = [word, number].map(|part| self.slice(part.value.clone()));
        announces(word, number, asked)
    }

    fn slice(&self, at: Range<usize>) -> &'a str {
        self.text.get(at).unwrap_or_default()
    }

    fn kind(&self, index: usize) -> Option<ParamKind> {
        self.slots.get(index).map(|slot| slot.param.kind)
    }

    /// Whether a further `#3` can only be one more of these elements, as nothing behind them is one.
    fn takes_more_ids(&self, index: usize) -> bool {
        let is_id = |kind: ParamKind| {
            matches!(
                kind,
                ParamKind::Element | ParamKind::Elements | ParamKind::Joint
            )
        };
        let mut later = self.slots.iter().skip(index + 1);
        let next = self.expected(index + 1, "");
        self.kind(index) == Some(ParamKind::Elements)
            && !later.any(|slot| is_id(slot.param.kind))
            && next.and_then(|index| self.kind(index)) != Some(ParamKind::Text)
    }

    fn takes_numbers(&self, index: usize) -> bool {
        let slot = self.slots.get(index).filter(|slot| !slot.inner);
        slot.is_some_and(|slot| lists_numbers(self.spec, slot.param.name))
    }

    /// Whether this is what there is of bars or boards.
    fn is_stock(&self, index: usize) -> bool {
        let slot = self.slots.get(index);
        takes_stock(self.spec) && slot.is_some_and(|slot| slot.param.name == STOCK)
    }

    /// Puts these behind the lengths that were given already. Returns false if there are none.
    fn adds_stock(&mut self, index: usize, at: Range<usize>) -> bool {
        let more = self.slice(at.clone());
        let Some(place) = self.given.iter().position(|given| given.index == index) else {
            return false;
        };
        let mut given = self.given.remove(place);
        let before = given.value.as_str().unwrap_or_default();
        given.value = Value::from(format!("{before} {more}"));
        given.at = at;
        self.given.push(given);
        true
    }

    /// Refuses a loose number that is no bar: whoever types `6000 5` means the saw.
    fn check_stock(&self, at: Range<usize>) -> Result<(), InputError> {
        /// No bar is shorter than this.
        const SHORTEST: f64 = 100.0;
        if self.spec.id != "list.cutting" {
            return Ok(());
        }
        let words: Vec<Argument> = args::split(self.slice(at.clone()), 0)?;
        let word = |index: Option<usize>| {
            let word = index.and_then(|index| words.get(index));
            word.map_or("", |word| {
                self.slice(at.clone()).get(word.value.clone()).unwrap_or("")
            })
        };
        for (index, own) in words.iter().enumerate() {
            let text = word(Some(index));
            if let Some(whole) = without_dots(text) {
                return Err(InputError::new(
                    at.start + own.value.start..at.start + own.value.end,
                    format!(
                        "The dot in {text} is a decimal point. Type thousands without it: {whole}"
                    ),
                    format!(
                        "Der Punkt in {text} trennt hier Nachkommastellen ab. Tausender schreib ohne Punkt: {whole}"
                    ),
                ));
            }
            let length = text.parse::<f64>();
            let is_counted =
                is_times(word(index.checked_sub(1))) || is_times(word(Some(index + 1)));
            if !is_counted && length.is_ok_and(|length| length < SHORTEST) {
                let own = at.start + own.value.start..at.start + own.value.end;
                return Err(self.saw_by_name(own));
            }
        }
        Ok(())
    }

    /// Why a loose number is not taken where bars or boards are told.
    fn saw_by_name(&self, at: Range<usize>) -> InputError {
        let word = self.spec.word;
        let (stock, both) = if self.spec.id == "list.boards" {
            ("2500x1250 2800x1250", ["", ""])
        } else {
            ("4000 5000 6000", [" trim=10", " besäumen_vorn=10"])
        };
        let [trim, vorn] = both;
        InputError::new(
            at,
            format!(
                "The numbers behind the command are what is in stock, all together. What the saw takes needs its name: {} {stock} kerf=5{trim}",
                word.en
            ),
            format!(
                "Die Zahlen hinter dem Befehl sind das Lager, alle beieinander. Was die Säge wegnimmt, kommt mit Namen: {} {stock} sägeschnitt=5{vorn}",
                word.de
            ),
        )
    }

    /// The file of a list, if it was not given yet and this is the name of one, whatever has its turn.
    fn list_file(&self, text: &str) -> Option<usize> {
        if self.spec.group != CommandGroup::List || !is_list_file(text) {
            return None;
        }
        let mut slots = self.slots.iter();
        let file = slots.position(|slot| slot.param.kind == ParamKind::Path);
        file.filter(|index| !self.is_given(*index))
    }

    fn is_given(&self, index: usize) -> bool {
        let mut given = self.given.iter();
        given.any(|given| given.index == index && !self.can_be_replaced(given))
    }

    /// Whether only the word of the command said this, and a value that is typed goes before.
    fn can_be_replaced(&self, given: &Given) -> bool {
        given.by_word.is_some() && self.kind(given.index) == Some(ParamKind::Angle)
    }

    /// Reads the value. `80x200` fills this length and the next one.
    fn take(&mut self, index: usize, at: Range<usize>, is_named: bool) -> Result<(), InputError> {
        let is_length = |index: usize| self.kind(index) == Some(ParamKind::Length);
        if !is_named
            && is_length(index)
            && is_length(index + 1)
            && !self.is_given(index + 1)
            && let Some((first, second)) = pair(self.slice(at.clone()))
        {
            self.take_one(index, at.start + first.start..at.start + first.end)?;
            self.next = index + 2;
            return self.take_one(index + 1, at.start + second.start..at.start + second.end);
        }
        self.take_one(index, at)
    }

    fn take_one(&mut self, index: usize, at: Range<usize>) -> Result<(), InputError> {
        let Some(Slot { param, inner }) = self.slots.get(index).copied() else {
            return Ok(());
        };
        let text = self.slice(at.clone());
        let value = told(self.specs, self.spec, &param, text, &self.context).map_err(|error| {
            if self.is_plane_cut_edit() && inner && number(text, Measure::Angle).is_ok() {
                return InputError {
                    at: at.clone(),
                    message: plane_cut_angle_message(),
                };
            }
            let message = self.one_or_all(&param, text).unwrap_or(error.message);
            in_param(InputError { message, ..error }, &param).shifted(at.start)
        })?;
        let place = match param.kind {
            ParamKind::Point if !is_distance(&param) => vector(&value),
            ParamKind::Points => value.as_array().and_then(|points| vector(points.last()?)),
            _ => None,
        };
        self.context.reference = place.or(self.context.reference);
        if (index == 0 || self.spec.id == JOINT_EDIT && param.name == "joints") && !inner {
            self.take_over(&value);
        }
        if param.kind == ParamKind::Angle {
            self.given.retain(|given| given.index != index);
        }
        self.given.push(Given {
            index,
            at,
            value,
            by_word: None,
        });
        Ok(())
    }

    /// Once it is clear which joint or which command it is about, their values can follow.
    fn take_over(&mut self, first: &Value) {
        let other = match self.spec.id {
            JOINT_EDIT => {
                let mut joints = self.context.joints.iter();
                let number =
                    super::edit_example(first, self.context.joints.iter().map(|(id, _)| *id));
                let joint = joints.find(|(id, _)| Some(*id) == number);
                joint.map(|(_, command)| *command)
            }
            PRESET_SAVE => first.as_str(),
            _ => None,
        };
        let other = self.specs.iter().find(|spec| Some(spec.id) == other);
        let params = other.into_iter().flat_map(|other| other.params);
        let params = params.filter(|param| takes_over(self.spec, param));
        self.slots.extend(params.map(|param| Slot {
            param: *param,
            inner: true,
        }));
    }

    fn is_plane_cut_edit(&self) -> bool {
        self.spec.id == JOINT_EDIT
            && self
                .said("joint")
                .and_then(Value::as_u64)
                .is_some_and(|id| {
                    self.context
                        .joints
                        .iter()
                        .any(|(own, command)| *own == id && *command == "joint.plane_cut")
                })
    }

    /// Why several elements cannot stand where a pair begins, and how to say it.
    fn one_or_all(&self, param: &ParamSpec, text: &str) -> Option<Message> {
        let [pair, _] = ways(self.spec)?;
        if param.kind != ParamKind::Element || !names_several(text) || !pair.contains(&param.name) {
            return None;
        }
        let each = ids(text).split([',', ';', ' ', '-']);
        let mut each = each.filter(|id| !id.is_empty());
        let (first, second) = (each.next()?, each.next()?);
        let all: String = ids(text).split_whitespace().collect();
        let word = self.spec.word;
        Some(Message::new(
            format!(
                "Only one element belongs here. For the pair: {0} {first} {second}. For all that touch: {0} elements={all}",
                word.en
            ),
            format!(
                "Hier gehört genau ein Holz hin. Als Paar: {0} {first} {second}. Für alle, die sich berühren: {0} hölzer={all}",
                word.de
            ),
        ))
    }

    /// The name of the parameter, if it belongs to one of the two ways of the command.
    fn way_at(&self, index: usize) -> Option<usize> {
        let slot = self.slots.get(index).filter(|slot| !slot.inner)?;
        way_of(self.spec, slot.param.name)
    }

    /// Whether it was given already, or something of the other way was.
    fn is_settled(&self, index: usize) -> bool {
        let way = self.way_at(index);
        let other_way = way.is_some_and(|way| {
            let mut given = self.given.iter();
            given.any(|given| self.way_at(given.index) == Some(1 - way))
        });
        self.is_given(index) || other_way
    }

    /// Whether a value without a name can be for this parameter, whatever was said before.
    fn is_in_turn(&self, slot: &Slot) -> bool {
        (slot.inner || is_bare(self.spec, &slot.param))
            && !is_extra(&slot.param)
            && !is_by_name(self.spec, slot.param.name)
    }

    /// The parameters that can still come, from this one on.
    fn open(&self, from: usize, text: &str) -> impl Iterator<Item = usize> {
        let is_text = |index: Option<usize>| {
            index.and_then(|index| self.kind(index)) == Some(ParamKind::Text)
        };
        let is_named = names_elements(text)
            && !(is_like_name(text) && is_text(self.unanswered(from, true).next()));
        self.unanswered(from, !self.context.selection.is_empty() && !is_named)
    }

    /// The same, if the selection has answered the question for elements or not.
    fn unanswered(&self, from: usize, answered: bool) -> impl Iterator<Item = usize> {
        let slots = self.slots.iter().enumerate().skip(from);
        let open = slots.filter(move |(index, slot)| {
            self.is_in_turn(slot)
                && self.way_at(*index).is_none_or(|way| way == self.way)
                && !self.is_given(*index)
                && !(answered && follows_selection(&slot.param))
                && (slot.inner || !is_spared(self.spec, slot.param.name, |name| self.said(name)))
        });
        open.map(|(index, _)| index)
    }

    /// What the line says for this parameter of the command itself.
    fn said(&self, name: &str) -> Option<&Value> {
        said_in(&self.given, &self.slots, name)
    }

    /// The parameter whose turn it is, from this one on. What belongs to a way that was begun goes
    /// first: `öffnung 1 3500` is the wall and how far along it.
    fn expected(&self, from: usize, text: &str) -> Option<usize> {
        let is_begun = |way: usize| {
            let mut given = self.given.iter();
            given.any(|given| self.way_at(given.index) == Some(way))
        };
        let of_way = |index: &usize| self.way_at(*index).is_some_and(is_begun);
        let first = self.open(from, text).find(of_way);
        first.or_else(|| self.open(from, text).next())
    }

    /// The parameter an unnamed value is for; none if it is to be left out.
    fn positional(&mut self, argument: &Argument) -> Result<Option<usize>, InputError> {
        let at = argument.value.clone();
        let text = self.slice(at.clone());
        let is_free = !argument.quoted;
        if let Some(file) = self.list_file(text.trim_matches('"')) {
            return Ok(Some(file));
        }
        if is_free && takes_stock(self.spec) && is_stock_word(text) {
            let stock = (0..self.slots.len()).find(|index| self.is_stock(*index));
            // Bars go on behind a named value: `6000 kerf=4 5000`. A board has two sides.
            let goes_on = self.spec.id == "list.cutting" || text.contains(['x', 'X', '×', '*']);
            let stock = stock.filter(|index| goes_on || !self.is_given(*index));
            return match stock {
                Some(stock) => Ok(Some(stock)),
                None => Err(self.saw_by_name(at)),
            };
        }
        if is_free && lists_numbers(self.spec, NUMBERS) && is_numbers(text) {
            let mut slots = self.slots.iter();
            let numbers = slots.position(|slot| slot.param.name == NUMBERS);
            if let Some(index) = numbers.filter(|index| !self.is_given(*index)) {
                return Ok(Some(index));
            }
        }
        if self.names_units(text) {
            let mut slots = self.slots.iter();
            let elements = slots.position(|slot| follows_selection(&slot.param));
            if let Some(index) = elements.filter(|index| !self.is_settled(*index)) {
                if self.expected(self.next, "") == Some(index) {
                    self.next = index + 1;
                }
                self.way = self.way_at(index).unwrap_or(self.way);
                return Ok(Some(index));
            }
        }
        if is_free && moving::is_moving(self.spec) {
            self.start_before(text);
            return self.place(text, at);
        }
        let expected = self.expected(self.next, text);
        if is_free && let Some(index) = self.elsewhere(expected, text) {
            let is_choice = matches!(
                self.kind(index),
                Some(ParamKind::Choice(_) | ParamKind::Choices(_))
            );
            // `querschnitt unten 100 140`: the measures still have their turn.
            if is_choice && self.spec.id != "modify.section" {
                // `länge ende 500`: what stands before it is asked for afterwards.
                self.next = index + 1;
            }
            return Ok(Some(index));
        }
        let Some(mut index) = expected else {
            // Nobody is asked for the language, but `sprache deutsch` says it.
            return match self.slots.as_slice() {
                [only] if is_language(&only.param) && !self.is_given(0) => Ok(Some(0)),
                _ => Err(self.too_many(at)),
            };
        };
        let is_in_order = self.open(self.next, text).next() == expected;
        if argument.quoted || text != "_" {
            index = self.without_elements(index, text).unwrap_or(index);
        }
        if is_free {
            index = self.past_choices(index, text).unwrap_or(index);
        }
        // What came before its turn leaves the others where they are.
        if is_in_order || text == "_" {
            self.next = index + 1;
        }
        if is_free && text == "_" {
            return Ok(None);
        }
        // `@` before any point of the line is the distance itself.
        if text.starts_with('@') && way_of(self.spec, "by") == Some(1) && self.way == 0 {
            let is_first = |index: &usize| {
                let first = ways(self.spec).and_then(|[first, _]| first.first().copied());
                self.slots.get(*index).map(|slot| slot.param.name) == first
            };
            let mut slots = self.slots.iter();
            let distance = slots.position(|slot| is_distance(&slot.param));
            if let Some(distance) = distance.filter(|_| is_first(&index)) {
                self.way = 1;
                return Ok(Some(distance));
            }
        }
        Ok(Some(index))
    }

    /// Makes the point before this one the first of two, if it was not named.
    fn start_before(&mut self, text: &str) {
        if !moving::follows_start(self.spec, text, |name| self.said(name)) {
            return;
        }
        let place = |name: &str| self.slots.iter().position(|slot| slot.param.name == name);
        let (Some(from), Some(to)) = (place("from"), place("to")) else {
            return;
        };
        let line = self.text;
        let is_bare = |given: &&mut Given| {
            let before = line.get(..given.at.start).unwrap_or_default();
            given.index == to && !before.trim_end().ends_with('=')
        };
        if let Some(given) = self.given.iter_mut().find(is_bare) {
            given.index = from;
        }
    }

    /// The parameter an unnamed value is for where the value itself says so, whatever the order.
    fn place(&self, text: &str, at: Range<usize>) -> Result<Option<usize>, InputError> {
        if text == "_" {
            return Ok(None);
        }
        let mut slots = self.slots.iter();
        let elements = slots.position(|slot| follows_selection(&slot.param));
        let elements = elements.filter(|index| !self.is_given(*index));
        let is_first = self.given.is_empty() && self.context.selection.is_empty();
        if let Some(elements) = elements
            && (names_elements(text)
                || is_first && names_ids(text) && (!text.contains(';') || self.are_elements(text)))
        {
            return Ok(Some(elements));
        }
        let name = moving::place_of(self.spec, text, |name| self.said(name));
        let mut slots = self.slots.iter();
        let place = name.and_then(|name| slots.position(|slot| slot.param.name == name));
        // Whatever it is, the open question says best what belongs here.
        let has_way = moving::way_with(self.spec, |name| self.said(name)).is_some();
        let is_way = |index: &usize| {
            self.slots
                .get(*index)
                .is_some_and(|slot| slot.param.name == "way")
        };
        let open = self
            .unanswered(0, true)
            .find(|index| !(has_way && is_way(index)));
        match place.or(open) {
            Some(place) => Ok(Some(place)),
            None => Err(self.too_many(at)),
        }
    }

    fn too_many(&self, at: Range<usize>) -> InputError {
        InputError::new(
            at.start..self.text.trim_end().len(),
            "The command does not take that many values",
            "So viele Angaben braucht der Befehl nicht",
        )
    }

    /// The parameter that the word is [`meant`] for, if it is another one than the expected.
    fn elsewhere(&mut self, expected: Option<usize>, text: &str) -> Option<usize> {
        // The first value can name a wall even if elements are selected.
        let is_first = self.next == 0 && self.given.iter().all(|given| given.by_word.is_some());
        let mut slots = self.slots.iter();
        let first = slots.position(|slot| self.is_in_turn(slot));
        let slot = |index: Option<usize>| index.and_then(|index| self.slots.get(index));
        let is_end = slot(expected).is_some_and(|slot| is_end(self.spec, &slot.param));
        let asked = slot(if is_first && !is_end { first } else { expected });
        let name = meant(self.spec, asked.map(|slot| &slot.param), text, false)?;
        let mut slots = self.slots.iter();
        let index = slots.position(|slot| !slot.inner && slot.param.name == name)?;
        if self.is_settled(index) {
            return None;
        }
        self.way = self.way_at(index).unwrap_or(self.way);
        Some(index)
    }

    /// Goes on to the next parameter where elements have their turn, the text names none and the
    /// next one can read it. The elements are asked for afterwards, or all are meant.
    fn without_elements(&self, index: usize, text: &str) -> Option<usize> {
        let own = self.slots.get(index)?.param;
        // `elementschrauben alle Ecke` and `elementschrauben Ecke`: a situation is no number of a wall.
        let is_wall = self.spec.id == "wall.screws" && own.name == "wall";
        if !(is_wall || follows_selection(&own)) || names_elements(text) {
            return None;
        }
        let next = self.expected(index + 1, text)?;
        let param = self.slots.get(next)?.param;
        let is_place =
            param.kind == ParamKind::Point && text.contains(';') && !self.are_elements(text);
        let reads = |param| told(self.specs, self.spec, param, text, &self.context).is_ok();
        if (is_place || !names_ids(text)) && reads(&param) {
            return Some(next);
        }
        self.without_elements(next, text)
    }

    /// Whether `81;84;87` are three timbers and no point, where the turn is with the elements: each of the numbers is
    /// one in the drawing, and somebody has to say which ones are meant.
    fn are_elements(&self, text: &str) -> bool {
        let is_known = |id: &str| {
            let id = id.trim().parse::<u64>();
            id.is_ok_and(|id| self.context.elements.binary_search(&id).is_ok())
        };
        self.context.selection.is_empty() && !takes_all(self.spec) && text.split(';').all(is_known)
    }

    /// Goes on from a choice that has a default, if the text is a number and none of the choices, to the
    /// next parameter that takes a number: `dach alle 35` is the pitch. A text and an id can be a
    /// number as well, so nothing is passed over behind those, nor anything that is needed. No thing on a plan has a
    /// number as its key: `implanschieben 5 10` moves what is chosen.
    fn past_choices(&self, index: usize, text: &str) -> Option<usize> {
        let param = self.slots.get(index)?.param;
        let is_choice = matches!(
            param.kind,
            ParamKind::Choice(_) | ParamKind::Choices(_) | ParamKind::Flag
        );
        let measures = [Measure::Plain, Measure::Length, Measure::Angle];
        let mut measures = measures.into_iter();
        let is_number =
            pair(text).is_some() || measures.any(|measure| number(text, measure).is_ok());
        let is_thing = param.name == THINGS && param.kind == ParamKind::Keys;
        let fits = || told(self.specs, self.spec, &param, text, &self.context).is_ok();
        if !is_number || !is_thing && (!is_choice || fits()) {
            return None;
        }
        // The window knows which things are meant, so they are passed although they are needed.
        for later in self.open(index + usize::from(is_thing), text) {
            let param = self.slots.get(later)?.param;
            match param.kind {
                ParamKind::Length
                | ParamKind::Angle
                | ParamKind::Number
                | ParamKind::Amount
                | ParamKind::Count
                | ParamKind::CountFromZero
                | ParamKind::Counts => {
                    return Some(later);
                }
                ParamKind::Choice(_)
                | ParamKind::Choices(_)
                | ParamKind::Flag
                | ParamKind::Point
                | ParamKind::Points
                | ParamKind::Direction
                    if param.fallback != Fallback::Required => {}
                _ => return None,
            }
        }
        None
    }

    /// The parameter with this key or label, or the only one that begins or ends like it: `länge` is
    /// enough for the length of a tenon.
    fn named(&mut self, at: Range<usize>, value: Range<usize>) -> Result<usize, InputError> {
        let index = self.with_name(at.clone())?;
        let index = self.as_before(at.clone(), index, value.clone())?;
        let index = self.whole_distance(index, value).unwrap_or(index);
        if self.is_settled(index) {
            return Err(given_twice(at));
        }
        let slot = self.slots.get(index).filter(|slot| !slot.inner);
        if slot
            .is_some_and(|slot| moving::clashes(self.spec, slot.param.name, |name| self.said(name)))
        {
            return Err(InputError::new(
                at,
                "This does not go with the other values",
                "Das passt nicht zu den anderen Angaben",
            ));
        }
        self.way = self.way_at(index).unwrap_or(self.way);
        Ok(index)
    }

    /// The other parameter that the short name of `index` stands for as well, see [`BY_VALUE`], if the value is one for
    /// that: `geschoss=2800` is the height of a storey and `geschoss=EG` its name. Where the value could be for both, the
    /// line is refused with the names that are clear.
    fn as_before(
        &self,
        at: Range<usize>,
        index: usize,
        value: Range<usize>,
    ) -> Result<usize, InputError> {
        let typed = fold(self.slice(at.clone()));
        let text = self.slice(value);
        let is_sill = typed == "fensterbank" && self.spec.id.starts_with("windows.");
        // The word alone begins the label of another measure of the sill, and people mean how thick it is.
        let index = (self.slots.iter())
            .position(|slot| is_sill && slot.param.name == "sill")
            .unwrap_or(index);
        let Some(new) = self.slots.get(index).map(|slot| slot.param) else {
            return Ok(index);
        };
        if names(&new).contains(&typed) {
            return self.fitting(at, index, text);
        }
        if new.name == "sill" && !is_sill {
            return Ok(index);
        }
        let by_value = BY_VALUE.iter().find(|(command, name, _)| {
            *name == new.name && command.split(' ').any(|own| own == self.spec.id)
        });
        let older = match by_value {
            Some((_, _, older)) => *older,
            // `stelle=1811` is the distance along the wall and `stelle=1811;0` a place in the model.
            None if new.name == "at" && new.kind == ParamKind::Point => "position",
            None => return self.fitting(at, index, text),
        };
        let mut slots = self.slots.iter();
        let older = slots.position(|slot| !slot.inner && slot.param.name == older);
        let Some((older, old)) =
            older.and_then(|older| Some((older, self.slots.get(older)?.param)))
        else {
            return Ok(index);
        };
        let reads = |param: &ParamSpec| told(self.specs, self.spec, param, text, &self.context);
        let (is_new, is_old) = (reads(&new).is_ok(), reads(&old).is_ok());
        let is_number = number(text, Measure::Length).is_ok();
        let clear = |param: &ParamSpec, sign: &str| {
            [Language::English, Language::German]
                .map(|language| format!("{}={sign}{text}", typed_name(self.spec, param, language)))
        };
        let either = |own: [String; 2]| {
            let [own_en, own_de] = own;
            let [old_en, old_de] = clear(&old, "");
            let word = self.slice(at.clone());
            InputError::new(
                at.clone(),
                format!("“{word}” can mean two things here. Type {own_en} or {old_en}"),
                format!("„{word}“ kann hier zweierlei heißen. Schreib {own_de} oder {old_de}"),
            )
        };
        match (self.spec.id, new.name) {
            ("canopy.create", "wall") if is_new => self
                .wall_or_timber(text)
                .map(|is_wall| if is_wall { index } else { older })
                .ok_or_else(|| either([format!("wall={text}"), format!("wand=Wand {text}")])),
            // The beam at the house is never that high, and nobody walks under less.
            ("canopy.create" | "canopy.edit", "height") => {
                let height = number(text, Measure::Length);
                let is_beam = height.is_ok_and(|height| height < 1000.0);
                Ok(if is_beam { older } else { index })
            }
            ("floor.frame", "elements") if is_number => Err(either(clear(&new, "#"))),
            ("roof.edit", "pitch") | ("windows.inside" | "windows.outside", "sill") if is_new => {
                Err(either(clear(&new, "")))
            }
            ("roof.edit", "roof") if is_new && self.is_no_roof(text) => {
                let [en, de] = clear(&old, "");
                Err(InputError::new(
                    at,
                    format!("There is no roof {text}. For the pitch type {en}"),
                    format!("Ein Dach {text} gibt es nicht. Für die Neigung schreib {de}"),
                ))
            }
            // Every number is a text as well.
            _ if is_old && (!is_new || new.kind == ParamKind::Text) => Ok(older),
            _ => Ok(index),
        }
    }

    /// Whether the number is that of a wall and not of a timber; none if it is both, and the timber is not of that wall.
    fn wall_or_timber(&self, number: &str) -> Option<bool> {
        let title = format!("Wand {number}");
        let units = self.context.units.iter();
        let own = units.clone().find(|unit| unit.title.de == title);
        let timber: Option<u64> = number.parse().ok();
        let timber = timber.filter(|id| self.context.elements.binary_search(id).is_ok());
        match (own, timber) {
            (Some(wall), Some(timber)) if !wall.elements.contains(&timber) => None,
            (None, Some(_)) if !self.context.units.is_empty() => Some(false),
            _ => Some(true),
        }
    }

    /// Whether what is in the drawing is known and no roof has this number.
    fn is_no_roof(&self, number: &str) -> bool {
        let title = format!("Dach {number}");
        let mut units = self.context.units.iter();
        !self.context.units.is_empty() && !units.any(|unit| unit.title.de == title)
    }

    /// The parameters whose label begins like this, or else those whose label ends like it. Only if there is just one, it
    /// is meant.
    fn alike(&self, typed: &str) -> Vec<usize> {
        let like = |fits: &dyn Fn(&str) -> bool| -> Vec<usize> {
            let slots = self.slots.iter().enumerate();
            let like = slots.filter(|(_, slot)| {
                is_typed(&slot.param) && names(&slot.param).iter().any(|name| fits(name))
            });
            like.map(|(index, _)| index).collect()
        };
        let begin = like(&|name| name.starts_with(typed));
        if begin.is_empty() {
            like(&|name| name.ends_with(typed))
        } else {
            begin
        }
    }

    /// The parameter itself, unless its value fits only the one other whose label has the same word: then the line is
    /// refused with the name of that. `detailmuster stelle=0;0` means the place, which is called `ort`.
    fn fitting(&self, at: Range<usize>, index: usize, text: &str) -> Result<usize, InputError> {
        let word = self.slice(at.clone());
        let Some(own) = self.slots.get(index).map(|slot| slot.param) else {
            return Ok(index);
        };
        let reads =
            |param: &ParamSpec| told(self.specs, self.spec, param, text, &self.context).is_ok();
        let others = self.alike(&fold(word)).into_iter();
        let others = others.filter_map(|other| Some(self.slots.get(other)?.param));
        // Every word is a text, so a text says nothing.
        let others = others.filter(|other| other.name != own.name && other.kind != ParamKind::Text);
        let others: Vec<ParamSpec> = others.collect();
        match others.as_slice() {
            // Whoever types the key means this one.
            [other] if fold(own.name) != fold(word) && !reads(&own) && reads(other) => {
                let [en, de] = [Language::English, Language::German]
                    .map(|language| typed_name(self.spec, other, language));
                Err(InputError::new(
                    at,
                    format!("“{text}” does not fit “{word}”. For that type {en}={text}"),
                    format!("„{text}“ passt nicht zu „{word}“. Schreib dafür {de}={text}"),
                ))
            }
            _ => Ok(index),
        }
    }

    /// How to type a parameter in this language. Where only the key is left, the whole label says more to a German.
    fn name_to_type(&self, param: &ParamSpec, language: Language) -> String {
        let name = typed_name(self.spec, param, language);
        let label = split_label(param.label.de).0.to_lowercase();
        let is_own = |label: &str| {
            let is_same = |slot: &&Slot| split_label(slot.param.label.de).0.to_lowercase() == label;
            self.slots.iter().filter(is_same).count() == 1
        };
        let is_plain = label.chars().all(|c| c.is_alphanumeric() || c == ' ');
        if language == Language::German && name == param.name && is_plain && is_own(&label) {
            return label.replace(' ', "_");
        }
        name
    }

    /// Why a word that begins or ends the labels of several parameters is not enough.
    fn unclear(&self, at: Range<usize>, alike: &[usize]) -> InputError {
        let word = self.slice(at.clone());
        let list = |language, or: &str| {
            let slots = alike.iter().filter_map(|index| self.slots.get(*index));
            let names = slots.map(|slot| self.name_to_type(&slot.param, language) + "=");
            let names: Vec<_> = names.collect();
            match names.split_last() {
                Some((last, first)) if !first.is_empty() => {
                    format!("{} {or} {last}", first.join(", "))
                }
                _ => names.concat(),
            }
        };
        InputError::new(
            at,
            format!(
                "“{word}” can mean several things here. Type {}",
                list(Language::English, "or")
            ),
            format!(
                "„{word}“ kann hier mehreres heißen. Schreib {}",
                list(Language::German, "oder")
            ),
        )
    }

    /// `distance=1000;0;0` is the distance in all three directions at once, which has a parameter of its own.
    fn whole_distance(&self, index: usize, value: Range<usize>) -> Option<usize> {
        let named = self.slots.get(index)?.param;
        let is_whole =
            moving::is_moving(self.spec) && named.name == "distance" && is_point(self.slice(value));
        let mut slots = self.slots.iter();
        slots.position(|slot| is_whole && slot.param.name == "by")
    }

    /// Of the parameters called or beginning like this the one that goes with what is said already, where the
    /// ways of a command have the same names: something stays at a section and at a roof.
    fn of_way(&self, typed: &str) -> Option<usize> {
        if !moving::is_moving(self.spec) {
            return None;
        }
        let slots = self.slots.iter().enumerate().filter(|(index, slot)| {
            let clashes = moving::clashes(self.spec, slot.param.name, |name| self.said(name));
            !clashes && !self.is_given(*index) && is_typed(&slot.param)
        });
        let slots: Vec<_> = slots.collect();
        let mut keys = slots
            .iter()
            .filter(|(_, slot)| fold(slot.param.name) == typed);
        let mut exact = slots
            .iter()
            .filter(|(_, slot)| is_called(self.spec, &slot.param, typed));
        let begins = |slot: &Slot| names(&slot.param).iter().any(|own| own.starts_with(typed));
        let mut like = slots.iter().filter(|(_, slot)| begins(slot));
        let found = keys
            .next()
            .or_else(|| exact.next())
            .or_else(|| like.next().filter(|_| like.next().is_none()));
        found.map(|(index, _)| *index)
    }

    fn with_name(&mut self, at: Range<usize>) -> Result<usize, InputError> {
        let typed = fold(self.slice(at.clone()));
        if let Some(index) = self.of_way(&typed) {
            return Ok(index);
        }
        if let Some(key) = moving::way_called(self.spec, &typed)
            && self.said("way").is_none()
            && let Some(measure) = self
                .slots
                .iter()
                .position(|slot| slot.param.name == "measure")
        {
            // `höhe=240` says what gets another measure, and which.
            self.give_by_word("way", key, at);
            return Ok(measure);
        }
        let slots = || {
            let slots = self.slots.iter().enumerate();
            slots.filter(|(_, slot)| is_typed(&slot.param))
        };
        let exact = slots().filter(|(_, slot)| is_called(self.spec, &slot.param, &typed));
        let mut exact: Vec<_> = exact.collect();
        // The name of a parameter goes before a short name, and that before a label that says the same.
        exact.sort_by_key(|(_, slot)| {
            let is_short = is_short_name(self.spec, &slot.param, &typed);
            (fold(slot.param.name) != typed, !is_short)
        });
        let exact: Vec<usize> = exact.into_iter().map(|(index, _)| index).collect();
        // A preset has a name, and the beam it is for has one as well.
        let open = exact.iter().find(|index| !self.is_given(**index));
        let found = open.or(exact.first()).copied();
        if let Some(found) = found {
            return Ok(found);
        }
        let alike = self.alike(&typed);
        if let [only] = alike.as_slice() {
            return Ok(*only);
        }
        if self.is_plane_cut_edit() && is_angle_key(&typed) {
            return Err(InputError {
                at,
                message: plane_cut_angle_message(),
            });
        }
        if !alike.is_empty() {
            return Err(self.unclear(at, &alike));
        }
        Err({
            let list = |language| {
                let names = slots().map(|(_, slot)| typed_name(self.spec, &slot.param, language));
                names.collect::<Vec<_>>().join(", ")
            };
            InputError::new(
                at,
                format!(
                    "Not a value of this command. It takes: {}",
                    list(Language::English)
                ),
                format!(
                    "Das kennt der Befehl nicht. Möglich sind: {}",
                    list(Language::German)
                ),
            )
        })
    }
}

pub(crate) fn plane_cut_angle_message() -> Message {
    Message::new(
        "This cut is a plane cut, not an end cut, so it cannot be changed by angles. Change point, normal and keep, or release it and make a new end cut.",
        "Dieser Schnitt ist ein Kappschnitt, kein Stirnschnitt, und lässt sich nicht über Winkel ändern. Ändere Punkt, Normale und Behalten, oder löse ihn und setze einen neuen Stirnschnitt.",
    )
}

fn is_angle_key(typed: &str) -> bool {
    const KEYS: [&str; 6] = ["tilt", "turn", "neigung", "drehung", "angle", "winkel"];
    KEYS.contains(&typed) || (typed.len() >= 2 && KEYS.iter().any(|k| k.starts_with(typed)))
}

pub(crate) fn is_plane_cut_angle(text: &str) -> bool {
    number(text, Measure::Angle).is_ok()
        || text
            .split_once('=')
            .is_some_and(|(key, _)| is_angle_key(&fold(key.trim())))
}

/// Whether this can be a length or a size in stock: `6000`, `5x8000` or `2500x1250`.
fn is_stock_word(text: &str) -> bool {
    let is_sign = |c: char| matches!(c, '.' | ',' | ';' | 'x' | 'X' | '×' | '*');
    text.starts_with(|c: char| c.is_ascii_digit())
        && text.chars().all(|c| c.is_ascii_digit() || is_sign(c))
}

/// The number that `13.000` or `5x13.000` means to someone who sets dots between thousands; none if it has no such dots.
fn without_dots(text: &str) -> Option<String> {
    let length = text.rsplit(['x', 'X', '×', '*']).next()?;
    let mut groups = length.split('.');
    let first = groups.next()?;
    let is_first = (1..=3).contains(&first.len()) && !first.starts_with('0');
    let mut rest = groups.peekable();
    let is_grouped = rest.peek().is_some() && rest.all(|group| group.len() == 3);
    let is_number = length.chars().all(|c| c.is_ascii_digit() || c == '.');
    (is_first && is_grouped && is_number).then(|| text.replace('.', ""))
}

/// The sign between two measures, on its own.
fn is_times(text: &str) -> bool {
    matches!(text, "x" | "X" | "×")
}

/// Whether the text ends as the files do that lists are written to.
fn has_list_ending(text: &str) -> bool {
    let ending = text.trim_end_matches('"').rsplit_once('.');
    ending.is_some_and(|(_, ending)| {
        ["csv", "xlsx", "pdf"]
            .iter()
            .any(|own| ending.eq_ignore_ascii_case(own))
    })
}

/// Whether the text can only be the name of a file: by its ending, or it begins as a path does.
fn is_list_file(text: &str) -> bool {
    has_list_ending(text)
        || text.contains('\\')
        || text.starts_with('/')
        || text.get(1..3).is_some_and(|sign| sign == ":/")
}

/// Short names that lines before 0.7.0 used for another parameter: the commands, the parameter that has the name now, and
/// the older one. Both stay possible as far as the value tells which one is meant. No other name goes by its value.
const BY_VALUE: &[(&str, &str, &str)] = &[
    ("assembly.alike modify.transfer", "from", "end"),
    ("canopy.create", "wall", "elements"),
    ("canopy.create canopy.edit", "height", "ledger_height"),
    ("drawing.set", "along", "side"),
    ("drawing.set", "kind", "like"),
    ("floor.edit roof.edit", "outline", "from_walls"),
    ("floor.frame", "elements", "blocking_width"),
    ("floor.girder", "girder", "remove"),
    ("floor.joint roof.joint wall.joint", "joint", "remove"),
    (
        "floor.opening roof.opening timberwall.opening",
        "opening",
        "remove",
    ),
    ("joint.recess", "side", "breadth"),
    ("modify.cut_up", "kind", "spacing"),
    ("roof.create", "gables", "verge"),
    ("roof.dormer", "dormer", "remove"),
    ("roof.dormer", "roof", "kind"),
    ("roof.edit", "pitch", "break_pitch"),
    ("roof.edit", "roof", "pitch"),
    ("stair.create", "storey", "height"),
    ("windows.inside", "sill", "ears"),
    ("windows.outside", "sill", "tuck"),
];

/// What the file of any command can be called before its `=`, whatever its label.
const FILE_WORDS: [&str; 4] = ["path", "file", "pfad", "datei"];

/// Whether this name, already folded, is one of the parameter.
fn is_called(spec: &CommandSpec, param: &ParamSpec, name: &str) -> bool {
    names(param).iter().any(|own| own == name)
        || param.kind == ParamKind::Path && FILE_WORDS.contains(&name)
        || is_short_name(spec, param, name)
}

/// Whether this is the short German name for typing, where the label is a phrase.
fn is_short_name(spec: &CommandSpec, param: &ParamSpec, name: &str) -> bool {
    let names = [
        german_name(spec.id, param.name),
        former_name(spec.id, param.name),
    ];
    names.into_iter().flatten().any(|own| fold(own) == name)
}

fn given_twice(at: Range<usize>) -> InputError {
    InputError::new(at, "This was already given", "Das wurde schon angegeben")
}

/// How the parameter can be called on a line.
fn names(param: &ParamSpec) -> [String; 3] {
    [param.name, param.label.de, param.label.en]
        .map(|name| fold(split_label(name).0).replace(' ', "_"))
}

/// Reads a point back from its JSON. One without a height is shown on height 0.
pub(crate) fn vector(value: &Value) -> Option<DVec3> {
    match value.as_array()?.as_slice() {
        [x, y, z] => Some(DVec3::new(x.as_f64()?, y.as_f64()?, z.as_f64()?)),
        [x, y] => Some(DVec3::new(x.as_f64()?, y.as_f64()?, 0.0)),
        _ => None,
    }
}

/// Says which parameter an error belongs to.
fn in_param(mut error: InputError, param: &ParamSpec) -> InputError {
    let (en, de) = (split_label(param.label.en).0, split_label(param.label.de).0);
    error.message.en = format!("{en}: {}", error.message.en);
    error.message.de = format!("{de}: {}", error.message.de);
    error
}
