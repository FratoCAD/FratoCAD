//! The command that a message offers: once as the line that a person types, once as data for a button and for programs.
//! Both come from one [`Line`], so they cannot say different things.

use frato_command::{Choice, Language, Next, ParamKind, Text, typed_name};
use frato_timber::ElementId;
use serde_json::{Map, Value};

use crate::modules;

/// A command with its values, in the order in which they are typed.
#[derive(Debug, Clone)]
pub(crate) struct Line {
    next: Next,
    en: String,
    de: String,
}

impl Line {
    pub fn new(id: &'static str, label: Text) -> Self {
        let word = modules::find(id).map_or(Text::new(id, id), |(_, spec)| spec.word);
        let params = Map::new();
        Self {
            next: Next { id, label, params },
            en: word.en.to_owned(),
            de: word.de.to_owned(),
        }
    }

    /// The same command by another word, which says this value as well: `treppenloch` is an opening for stairs.
    pub fn by_word(mut self, word: Text, name: &str, value: impl Into<Value>) -> Self {
        (self.en, self.de) = (word.en.to_owned(), word.de.to_owned());
        self.next.params.insert(name.to_owned(), value.into());
        self
    }

    /// Adds the key of a choice as somebody types it, without the name of the parameter.
    pub fn choice(mut self, name: &str, key: &str, typed: Text) -> Self {
        self.en += &format!(" {}", typed.en);
        self.de += &format!(" {}", typed.de);
        self.next.params.insert(name.to_owned(), key.into());
        self
    }

    /// Adds a value by its name.
    pub fn with(self, name: &str, value: impl Into<Value>) -> Self {
        self.add(name, value.into(), true)
    }

    /// Adds a timber without the name of the parameter, as `#8`.
    pub fn timber(mut self, name: &str, id: ElementId) -> Self {
        self.en += &format!(" {id}");
        self.de += &format!(" {id}");
        self.next.params.insert(name.to_owned(), id.0.into());
        self
    }

    /// The same where a command takes any number of them.
    pub fn timbers(mut self, name: &str, ids: &[ElementId]) -> Self {
        for id in ids {
            self = self.timber(name, *id);
        }
        let ids: Vec<u64> = ids.iter().map(|id| id.0).collect();
        self.next.params.insert(name.to_owned(), ids.into());
        self
    }

    /// Adds a value by the name that somebody types in each language.
    pub fn called(mut self, name: &str, typed_name: Text, value: impl Into<Value>) -> Self {
        let value = value.into();
        self.write(typed_name, &value);
        self.next.params.insert(name.to_owned(), value);
        self
    }

    fn write(&mut self, name: Text, value: &Value) {
        self.en += &format!(" {}={}", name.en, typed(value, Language::English));
        self.de += &format!(" {}={}", name.de, typed(value, Language::German));
    }

    /// The same for a value of the joint that is being changed.
    pub fn inside(mut self, name: &str, typed_name: Text, value: impl Into<Value>) -> Self {
        let value = value.into();
        self.write(typed_name, &value);
        let params = self.next.params.entry("params");
        if let Some(inner) = params.or_insert_with(|| Map::new().into()).as_object_mut() {
            inner.insert(name.to_owned(), value);
        }
        self
    }

    /// Adds a value that stands on the line without its name.
    pub fn bare(self, name: &str, value: impl Into<Value>) -> Self {
        self.add(name, value.into(), false)
    }

    fn add(mut self, name: &str, value: Value, named: bool) -> Self {
        for (line, language) in [
            (&mut self.en, Language::English),
            (&mut self.de, Language::German),
        ] {
            let (name, value) = words(self.next.id, name, &value, language);
            *line += " ";
            if named {
                *line += &name;
                *line += "=";
            }
            *line += &value;
        }
        self.next.params.insert(name.to_owned(), value);
        self
    }

    /// The line in its quotes, English and German.
    pub fn quoted(&self) -> (String, String) {
        (format!("`{}`", self.en), format!("„{}“", self.de))
    }
}

impl From<Line> for Next {
    fn from(line: Line) -> Self {
        line.next
    }
}

/// A value of a command with its name in the words of the window: `stützen=ja`.
pub(crate) fn named(id: &str, name: &str, value: &Value, language: Language) -> String {
    let (name, value) = words(id, name, value, language);
    format!("{name}={value}")
}

fn words(id: &str, name: &str, value: &Value, language: Language) -> (String, String) {
    let spec = modules::find(id).ok().map(|(_, spec)| spec);
    let param = spec.and_then(|spec| {
        let param = spec.params.iter().find(|param| param.name == name)?;
        Some((spec, param))
    });
    let word = param.map(|(spec, param)| typed_name(spec, param, language));
    let value = match (param.map(|(_, param)| param.kind), value.as_str()) {
        (Some(ParamKind::Choice(choices)), Some(key)) => typed_choice(choices, key, language),
        _ => typed(value, language),
    };
    (word.unwrap_or_else(|| name.to_owned()), value)
}

/// The word for a choice, or its key if no single word of its label stands for it alone.
pub(crate) fn typed_choice(choices: &[Choice], key: &str, language: Language) -> String {
    let own = choices.iter().find(|choice| choice.key == key);
    let word = own.map(|choice| {
        let label = choice.label.get(language);
        let mut words = label.split(|c: char| !c.is_alphanumeric());
        words.next().unwrap_or_default().to_lowercase()
    });
    let word = word.filter(|word| !word.is_empty());
    let is_alone = |word: &String| {
        let mut others = choices.iter().filter(|choice| choice.key != key);
        !others.any(|other| {
            let mut names = [other.key, other.label.en, other.label.de].into_iter();
            names.any(|name| name.to_lowercase().starts_with(word.as_str()))
        })
    };
    word.filter(is_alone).unwrap_or_else(|| key.to_owned())
}

/// How somebody types a value.
fn typed(value: &Value, language: Language) -> String {
    let german = language == Language::German;
    match value {
        Value::Bool(is_so) => match (is_so, german) {
            (true, true) => "ja",
            (true, false) => "yes",
            (false, true) => "nein",
            (false, false) => "no",
        }
        .to_owned(),
        // Points stand apart, and their coordinates together.
        Value::Array(list) if list.iter().any(Value::is_array) => {
            let list = list.iter().map(|value| typed(value, language));
            list.collect::<Vec<_>>().join(" ")
        }
        Value::Array(list) => {
            let list = list.iter().map(|value| typed(value, language));
            list.collect::<Vec<_>>().join(";")
        }
        // 5300.0 is typed as 5300.
        Value::Number(number) => {
            let text = number.as_f64().map_or_else(String::new, |v| v.to_string());
            if german { text.replace('.', ",") } else { text }
        }
        Value::String(text) => text.clone(),
        Value::Null | Value::Object(_) => String::new(),
    }
}
