//! The page of all commands in the manual, in German or English, made from the command table of the session, so that it
//! cannot be out of date: every word, what it does, its values with units and defaults.

use frato_command::{
    Choice, CommandGroup, CommandSpec, Fallback, Language, ParamKind, ParamSpec, Text,
};

/// The name of the page; it stands in the order of the pages.
pub const STEM: &str = "alle-befehle";

const GROUPS: [(CommandGroup, Text); 6] = [
    (CommandGroup::File, Text::new("File", "Datei")),
    (CommandGroup::Edit, Text::new("Edit", "Bearbeiten")),
    (CommandGroup::Create, Text::new("Draw", "Zeichnen")),
    (CommandGroup::Modify, Text::new("Change", "Ändern")),
    (CommandGroup::Joint, Text::new("Join", "Verbinden")),
    (
        CommandGroup::List,
        Text::new("Lists and checks", "Listen und Prüfungen"),
    ),
];

/// A cell of a table: no line breaks, and the bar of a table is written out.
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

fn kind(param: &ParamSpec, language: Language) -> String {
    let one_of = |choices: &[Choice], words: Text| {
        let keys: Vec<String> = choices.iter().map(|c| format!("`{}`", c.key)).collect();
        format!("{} {}", words.get(language), keys.join(", "))
    };
    let words = match param.kind {
        ParamKind::Choice(choices) => return one_of(choices, Text::new("one of", "eins von")),
        ParamKind::Choices(choices) => {
            return one_of(choices, Text::new("several of", "mehrere von"));
        }
        ParamKind::Length => Text::new("length in mm", "Länge in mm"),
        ParamKind::Angle => Text::new("angle in degrees", "Winkel in Grad"),
        ParamKind::Count => Text::new("count", "Anzahl"),
        ParamKind::CountFromZero => Text::new("count from 0", "Anzahl ab 0"),
        ParamKind::Counts => Text::new("number, several with commas", "Nummer, mehrere mit Komma"),
        ParamKind::Number | ParamKind::Amount => Text::new("number", "Zahl"),
        ParamKind::Text => Text::new("text", "Text"),
        ParamKind::Flag => Text::new("yes or no", "ja oder nein"),
        ParamKind::Point => Text::new("point", "Punkt"),
        ParamKind::Direction => Text::new("direction", "Richtung"),
        ParamKind::Element => Text::new("element", "Holz"),
        ParamKind::Elements => Text::new("elements", "Hölzer"),
        ParamKind::Joint => Text::new("joint", "Verbindung"),
        ParamKind::Path => Text::new("file", "Datei"),
        ParamKind::Points => Text::new("points", "Punkte"),
        ParamKind::Keys => Text::new("keys", "Schlüssel"),
        ParamKind::PointLists => Text::new("lists of points", "Punktlisten"),
        ParamKind::Object => Text::new("values of the other command", "Werte des anderen Befehls"),
    };
    words.get(language).to_owned()
}

fn number(value: f64, language: Language) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match language {
        Language::German => text.replace('.', ","),
        Language::English => text.to_owned(),
    }
}

fn fallback(param: &ParamSpec, language: Language) -> String {
    let usual = Text::new("default", "Vorgabe").get(language);
    match param.fallback {
        Fallback::Required => Text::new("needed", "nötig").get(language).to_owned(),
        Fallback::Optional | Fallback::Text("") => Text::new("can be left out", "kann fehlen")
            .get(language)
            .to_owned(),
        Fallback::Number(value) => match param.kind {
            ParamKind::Length => format!("{usual} {} mm", number(value, language)),
            ParamKind::Angle => format!("{usual} {}°", number(value.to_degrees(), language)),
            _ => format!("{usual} {}", number(value, language)),
        },
        Fallback::Text(text) => format!("{usual} `{text}`"),
        Fallback::Flag(true) => format!("{usual} {}", Text::new("yes", "ja").get(language)),
        Fallback::Flag(false) => format!("{usual} {}", Text::new("no", "nein").get(language)),
    }
}

fn values(spec: &CommandSpec, language: Language) -> String {
    let all: Vec<String> = spec
        .params
        .iter()
        .map(|param| {
            let label = param.label.get(language);
            format!(
                "`{}` {label} ({}; {})",
                param.name,
                kind(param, language),
                fallback(param, language)
            )
        })
        .collect();
    cell(&all.join("; "))
}

/// The Markdown of the page.
pub fn page(specs: &[CommandSpec], language: Language) -> String {
    let (top, columns, other) = match language {
        Language::German => (
            "# Alle Befehle\n\nDiese Seite ist aus der Befehlstabelle des Programms gemacht und \
             stimmt deshalb immer. Du tippst das Wort und danach die Werte in der Reihenfolge der \
             Spalte „Werte“, oder du nennst sie mit `name=wert`. Maße sind Millimeter, Winkel Grad. \
             Das englische Wort geht auch.\n",
            "| Wort | Englisch | Wirkung | Werte |",
            Language::English,
        ),
        Language::English => (
            "# All commands\n\nThis page is made from the command table of the program, so it is always \
             right. You type the word and then the values in the order of the column “Values”, or you \
             name them with `name=value`. Measures are millimetres, angles degrees. The German word \
             works as well.\n",
            "| Word | German | What it does | Values |",
            Language::German,
        ),
    };
    let mut text = String::from(top);
    for (group, name) in GROUPS {
        let mut rows: Vec<&CommandSpec> = specs.iter().filter(|s| s.group == group).collect();
        if rows.is_empty() {
            continue;
        }
        rows.sort_by_key(|spec| spec.word.get(language));
        let name = name.get(language);
        text.push_str(&format!("\n## {name}\n\n{columns}\n|---|---|---|---|\n"));
        for spec in rows {
            let values = match spec.params.is_empty() {
                true => Text::new("none", "keine").get(language).to_owned(),
                false => values(spec, language),
            };
            text.push_str(&format!(
                "| `{}` | `{}` | {} | {} |\n",
                cell(spec.word.get(language)),
                cell(spec.word.get(other)),
                cell(spec.help.get(language)),
                values
            ));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_its_row_with_values() {
        let specs = frato_session::SPECS.clone();
        let [text, english] =
            [Language::German, Language::English].map(|language| page(&specs, language));
        // A row stands in its group, whatever the word is.
        for spec in &specs {
            let (de, en) = (spec.word.de, spec.word.en);
            let is_there = text.contains(&format!("| `{de}` | `{en}` |"))
                && english.contains(&format!("| `{en}` | `{de}` | {}", cell(spec.help.en)));
            assert!(is_there, "{} is missing", spec.id);
        }
        // Derived by hand: the beam has a default length for its cross-section, in millimetres.
        assert!(text.contains("`balken`"));
        assert!(text.contains("Vorgabe 200 mm") || text.contains("Vorgabe 80 mm"));
    }
}
