//! Turns values into text as people of each language write them.

use frato_command::{Cell, Choice, Language, ListColumn, ParamKind, colour};
use serde_json::Value;

use crate::{keys::Keys, snapshot::Snapshot, texts};

/// At most this many decimals, without zeros at the end. The parser reads the result back.
pub(crate) fn decimal(value: f64, decimals: usize, language: Language) -> String {
    let mut text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    }
    if text == "-0" {
        text.remove(0);
    }
    localized(text, language)
}

/// The name of a usual colour, any other as it is written, `#rrggbb`.
pub(crate) fn colour(text: &str, language: Language) -> String {
    let name = colour::from_hex(text).and_then(colour::name_of);
    name.map_or(text, |name| name.get(language)).to_owned()
}

/// Exactly this many decimals, for columns of numbers.
pub(crate) fn fixed(value: f64, decimals: u8, language: Language) -> String {
    localized(format!("{value:.*}", usize::from(decimals)), language)
}

fn localized(text: String, language: Language) -> String {
    match language {
        Language::English => text,
        Language::German => text.replace('.', ","),
    }
}

pub(crate) fn cell(cell: &Cell, language: Language) -> String {
    match cell {
        Cell::Empty => String::new(),
        Cell::Text(text) => text.clone(),
        Cell::Integer(value) => value.to_string(),
        Cell::Number { value, decimals } => fixed(*value, *decimals, language),
    }
}

/// What a column shows, by its key: a second column of a field has a number behind it, `length#2`.
pub(crate) fn field_of(key: &str) -> &str {
    key.split_once('#').map_or(key, |(field, _)| field)
}

/// A cell as the window shows it: read at a glance, where the file has every digit. Decimals that somebody chose stay.
pub(crate) fn cell_in(column: &ListColumn, content: &Cell, language: Language) -> String {
    let Cell::Number { value, .. } = content else {
        return cell(content, language);
    };
    let field = field_of(&column.key);
    match column.unit.as_str() {
        _ if column.has_own_decimals => cell(content, language),
        "m3" => fixed(*value, 3, language),
        "kg" => fixed(*value, 1, language),
        // Sides like in the list of all timbers: 80 and 80,5.
        "mm" if field.ends_with("width") || field.ends_with("height") => {
            decimal(*value, 1, language)
        }
        _ => cell(content, language),
    }
}

/// `mm`, `°` or nothing.
pub(crate) fn unit(kind: ParamKind) -> &'static str {
    match kind {
        ParamKind::Length | ParamKind::Point | ParamKind::Points | ParamKind::Direction => "mm",
        ParamKind::Angle => "°",
        _ => "",
    }
}

fn list(value: &Value, separator: &str, item: impl Fn(&Value) -> Option<String>) -> Option<String> {
    let items: Option<Vec<_>> = value.as_array()?.iter().map(item).collect();
    Some(items?.join(separator))
}

/// A parameter as one would type it, so that it can be edited and read again.
pub(crate) fn typed(kind: ParamKind, value: &Value, language: Language) -> String {
    let id = |value: &Value| Some(format!("#{}", value.as_u64()?));
    let point = |value: &Value| {
        list(value, ";", |value| {
            Some(decimal(value.as_f64()?, 4, language))
        })
    };
    let choice = |choices: &[Choice], value: &Value| {
        let mut choices = choices.iter();
        let choice = choices.find(|choice| value.as_str() == Some(choice.key))?;
        Some(texts::split_label(choice.label.get(language)).0.to_owned())
    };
    let text = match kind {
        // As it was typed, or a number.
        ParamKind::Amount => value.as_str().map(str::to_owned).or_else(|| {
            let value = value.as_f64()?.to_string();
            Some(localized(value, language))
        }),
        ParamKind::Length | ParamKind::Number => {
            value.as_f64().map(|value| decimal(value, 4, language))
        }
        ParamKind::Angle => value
            .as_f64()
            .map(|value| decimal(value.to_degrees(), 4, language)),
        ParamKind::Point | ParamKind::Direction => point(value),
        ParamKind::Points => list(value, " ", point),
        ParamKind::Element | ParamKind::Joint => id(value),
        ParamKind::Elements => list(value, ", ", id),
        ParamKind::Counts if value.is_array() => {
            list(value, ",", |value| value.as_u64().map(|v| v.to_string()))
        }
        ParamKind::Count | ParamKind::CountFromZero | ParamKind::Counts => {
            value.as_u64().map(|value| value.to_string())
        }
        ParamKind::Flag => value.as_bool().map(|value| {
            if value { texts::YES } else { texts::NO }
                .get(language)
                .to_owned()
        }),
        ParamKind::Choice(choices) => choice(choices, value),
        ParamKind::Choices(choices) => list(value, ", ", |value| choice(choices, value)),
        ParamKind::Text | ParamKind::Path => value.as_str().map(str::to_owned),
        ParamKind::Keys => list(value, ", ", |key| key.as_str().map(str::to_owned)),
        ParamKind::PointLists | ParamKind::Object => Some(value.to_string()),
    };
    text.unwrap_or_default()
}

/// A parameter as it is shown among the answers: short, with names instead of ids.
pub(crate) fn shown(
    kind: ParamKind,
    value: &Value,
    language: Language,
    snapshot: &Snapshot,
) -> String {
    match kind {
        ParamKind::Element => value
            .as_u64()
            .map(|id| snapshot.element_name(id))
            .unwrap_or_default(),
        ParamKind::Elements => match value.as_array().map(Vec::as_slice) {
            Some([only]) => shown(ParamKind::Element, only, language, snapshot),
            Some(ids) => texts::elements(ids.len(), language),
            None => String::new(),
        },
        ParamKind::Points => {
            let points = value.as_array().map(Vec::len);
            texts::points(points.unwrap_or_default(), language)
        }
        ParamKind::Path => value
            .as_str()
            .and_then(|path| path.rsplit(['/', '\\']).next())
            .unwrap_or_default()
            .to_owned(),
        ParamKind::Angle => format!("{}°", typed(kind, value, language)),
        _ => typed(kind, value, language),
    }
}

/// A key that cannot be changed, such as `Ctrl+Enter`, as printed on the keyboard of the language.
pub(crate) fn shortcut(keys: &str, language: Language) -> String {
    let read = Keys::read(keys);
    read.map_or_else(|| keys.to_owned(), |keys| keys.shown(language))
}

#[cfg(test)]
mod tests {
    use frato_command::Message;
    use serde_json::json;

    use super::*;

    #[test]
    fn a_list_in_the_window_is_shorter_than_the_file_unless_somebody_chose() {
        let text = |key: &str, unit: &str, has_own_decimals, value, decimals| {
            let column = ListColumn {
                key: key.into(),
                label: Message::new("", ""),
                unit: unit.into(),
                numeric: true,
                has_own_decimals,
            };
            let cell = Cell::Number { value, decimals };
            cell_in(&column, &cell, Language::German)
        };
        assert_eq!(text("volume", "m3", false, 0.050585, 6), "0,051");
        assert_eq!(text("weight", "kg", false, 21.246, 3), "21,2");
        assert_eq!(text("weight", "kg", true, 21.246, 2), "21,25");
        assert_eq!(text("width", "mm", false, 80.0, 1), "80");
        assert_eq!(text("order_height", "mm", false, 80.5, 1), "80,5");
        assert_eq!(text("length", "mm", false, 3000.0, 1), "3000,0");
    }

    #[test]
    fn values_offered_for_changing_read_back_as_the_same_values() {
        let context = crate::input::Context::default();
        for (kind, value, german) in [
            (ParamKind::Length, json!(1234.5), "1234,5"),
            (ParamKind::Length, json!(100.0), "100"),
            (ParamKind::Point, json!([1.5, -2.0, 3.0]), "1,5;-2;3"),
            (ParamKind::Angle, json!(30.0_f64.to_radians()), "30"),
            (ParamKind::Count, json!(3), "3"),
            (ParamKind::Flag, json!(true), "ja"),
            (
                ParamKind::Points,
                json!([[0.0, 0.0, 0.0], [1.5, 0.0, 3.0]]),
                "0;0;0 1,5;0;3",
            ),
        ] {
            assert_eq!(typed(kind, &value, Language::German), german);
            for language in [Language::German, Language::English] {
                let text = typed(kind, &value, language);
                assert_eq!(
                    crate::input::value(kind, &text, &context),
                    Ok(value.clone())
                );
            }
        }
    }
}
