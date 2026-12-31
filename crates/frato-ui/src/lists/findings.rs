//! What a check has found, one line for each. A click selects the parts and moves the view there.

use frato_command::Outcome;

use super::*;

/// The commands whose answers are shown here.
const CHECKS: [&str; 2] = ["model.check", "list.check"];

/// More numbers than this cannot be told apart in the view.
const MOST_SPOTS: usize = 300;

/// How much around a place is shown at least, in millimetres.
const AROUND: f64 = 250.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Severity {
    Error,
    Warning,
    Hint,
}

#[derive(Debug, Clone, PartialEq)]
struct Finding {
    severity: Severity,
    text: Message,
    elements: Vec<u64>,
    /// Where it is, and how much around it matters.
    place: Option<(DVec3, f64)>,
}

/// The findings of the last check.
#[derive(Debug, Default)]
pub(crate) struct Findings {
    /// The check, to make it again.
    request: Option<Request>,
    summary: Option<Message>,
    list: Vec<Finding>,
    /// The one that was looked at last.
    chosen: Option<usize>,
    /// The model was changed since.
    pub is_old: bool,
    /// A check goes on beside the window.
    pub is_running: bool,
    /// Somebody pressed the button that ends it.
    pub is_ended: bool,
    /// The last check was stopped.
    pub is_stopped: bool,
    pub grid: Grid,
}

/// A place with the number of its finding, for the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// The first finding is number 1.
    pub number: usize,
    pub place: DVec3,
}

impl Severity {
    fn text(self) -> Text {
        match self {
            Self::Error => texts::ERROR,
            Self::Warning => texts::WARNING,
            Self::Hint => texts::REMARK,
        }
    }
}

impl Finding {
    /// The checks of the model and of the numbers answer in two forms, which share these names.
    fn read(value: &Value) -> Option<Self> {
        let message = |value: &Value| {
            let text = value.get("text")?;
            let part = |language: &str| text.get(language)?.as_str();
            Some(texts::quoted(&Message::new(part("en")?, part("de")?)))
        };
        let list = |name: &str| value.get(name).and_then(Value::as_array);
        let triple = |name: &str| {
            let numbers = list(name)?.iter().map(Value::as_f64);
            let numbers: Vec<f64> = numbers.collect::<Option<_>>()?;
            let point = <[f64; 3]>::try_from(numbers).ok().map(DVec3::from);
            point.filter(|point| point.is_finite())
        };
        let mut text = message(value)?;
        // What is different, part by part.
        for part in list("parts").into_iter().flatten().filter_map(message) {
            text.en = format!("{} – {}", text.en, part.en);
            text.de = format!("{} – {}", text.de, part.de);
        }
        let severity = match value.get("severity").and_then(Value::as_str) {
            Some("error") => Severity::Error,
            Some("hint") => Severity::Hint,
            _ => Severity::Warning,
        };
        let elements = list("elements").into_iter().flatten();
        let around = triple("size").map_or(AROUND, |size| size.max_element().max(AROUND));
        Some(Self {
            severity,
            text,
            elements: elements.filter_map(Value::as_u64).collect(),
            place: triple("place").map(|place| (place, around)),
        })
    }
}

impl Findings {
    /// Takes the answer of a check. False if it is none.
    pub fn take(&mut self, request: &Request, outcome: &Outcome) -> bool {
        if !CHECKS.contains(&request.id) {
            return false;
        }
        let found = ["findings", "groups"]
            .iter()
            .find_map(|name| outcome.value.get(name)?.as_array());
        *self = Self {
            request: Some(request.clone()),
            summary: texts::joined(&outcome.notes),
            list: found
                .into_iter()
                .flatten()
                .filter_map(Finding::read)
                .collect(),
            ..Self::default()
        };
        true
    }

    /// The check was stopped: what an earlier one has found goes too, so that nobody takes it for the answer.
    pub fn stop(&mut self) {
        *self = Self {
            request: self.request.take(),
            is_stopped: true,
            ..Self::default()
        };
    }

    pub fn count(&self) -> usize {
        self.list.len()
    }

    /// The numbers for the view.
    pub fn spots(&self) -> Vec<Spot> {
        let list = self.list.iter().enumerate();
        let spots = list.filter_map(|(index, finding)| {
            let (place, _) = finding.place?;
            Some(Spot {
                number: index + 1,
                place,
            })
        });
        spots.take(MOST_SPOTS).collect()
    }

    /// Whatever has an error or a warning, in rising order.
    pub fn elements(&self) -> Vec<u64> {
        let list = self.list.iter();
        let list = list.filter(|finding| finding.severity != Severity::Hint);
        let elements: BTreeSet<u64> = list.flat_map(|finding| finding.elements.clone()).collect();
        elements.into_iter().collect()
    }

    /// Goes to a finding whose number was clicked in the view.
    pub fn choose(&mut self, number: usize, snapshot: &Snapshot) -> Done {
        let index = number.saturating_sub(1);
        if let Some(row) = self.grid.order.iter().position(|other| *other == index) {
            self.grid.go(row, false);
        }
        self.show(index, snapshot)
    }

    fn show(&mut self, index: usize, snapshot: &Snapshot) -> Done {
        let Some(finding) = self.list.get(index) else {
            return Done::default();
        };
        self.chosen = Some(index);
        Done::show(&finding.elements, finding.place, snapshot)
    }
}

impl Lists {
    pub(super) fn finding_list(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let findings = &mut self.findings;
        let mut request = None;
        bar(ui, |ui| {
            let checks = CHECKS.iter().filter_map(|id| snapshot.spec(id));
            for spec in checks {
                let label = spec.label.get(language);
                if widgets::text_button(ui, theme, label, None, false).clicked() {
                    // The limits are those of last time. All elements, because whoever looks at a
                    // finding has only its own parts selected.
                    let last = findings.request.as_ref();
                    let last = last.filter(|request| request.id == spec.id);
                    let params = last.and_then(|request| request.params.as_object());
                    let mut params = params.cloned().unwrap_or_default();
                    let all = snapshot.elements.iter().map(|element| element.id);
                    params.insert("elements".to_owned(), all.collect());
                    request = Some(Request {
                        id: spec.id,
                        params: Value::Object(params),
                    });
                }
            }
            let summary = findings.summary.as_ref().map(|text| text.get(language));
            let is_old = findings.is_old && !findings.is_running;
            let old = is_old.then(|| texts::OLD_FINDINGS.get(language));
            let running = (findings.is_running).then(|| texts::CHECKING.get(language));
            for text in summary.into_iter().chain(old).chain(running) {
                ui.label(egui::RichText::new(text).color(theme.ink_quiet));
            }
            if findings.is_running {
                let label = texts::CANCEL.get(language);
                findings.is_ended |=
                    widgets::text_button(ui, theme, label, Some("Esc"), false).clicked();
            }
        });
        if request.is_some() {
            return Done {
                requests: request.into_iter().collect(),
                ..Done::default()
            };
        }
        if findings.list.is_empty() {
            let text = if findings.is_running {
                texts::FINDINGS_COME
            } else if findings.is_stopped {
                texts::STOPPED
            } else if findings.request.is_some() {
                texts::NOTHING_FOUND
            } else {
                texts::NOT_CHECKED
            };
            widgets::empty_state(ui, text.get(language), theme);
            return Done::default();
        }
        let column = |key, label: Text, least, grow, right| Column {
            key,
            label: label.get(language),
            unit: "",
            least,
            grow,
            right,
        };
        let columns = [
            column("number", texts::RUNNING_NUMBER, 50.0, 0.0, true),
            column("severity", texts::KIND, 104.0, 0.0, false),
            column("text", texts::FINDING, 160.0, 1.0, false),
        ];
        let list = &findings.list;
        let grid = &mut findings.grid;
        if grid.header(ui, &columns, theme, language) || grid.order.len() != list.len() {
            grid.arrange(list.len(), |a, b, key| match (list.get(a), list.get(b)) {
                (Some(a), Some(b)) if key == "severity" => a.severity.cmp(&b.severity),
                (Some(a), Some(b)) if key == "text" => {
                    a.text.get(language).cmp(b.text.get(language))
                }
                _ => a.cmp(&b),
            });
        }
        // One line often is not enough for the one that is looked at.
        let whole = findings.chosen.and_then(|index| list.get(index));
        let whole = whole.map(|finding| finding.text.get(language));
        let height = |text| widgets::paragraph_height(ui, text, space::L) + 2.0 * space::M;
        let view = TableView {
            name: ListTab::Findings.name(),
            label: texts::FINDINGS.get(language),
            columns: &columns,
            footer: whole.map_or(0.0, height),
            theme,
            language,
        };
        let index = |grid: &Grid, row: usize| grid.order.get(row).copied();
        let finding = |grid: &Grid, row: usize| list.get(index(grid, row)?);
        let chosen = findings.chosen;
        let look = |grid: &Grid, row: usize| {
            let Some(finding) = finding(grid, row) else {
                return RowLook::default();
            };
            let text = finding.text.get(language);
            RowLook {
                selected: chosen.is_some() && index(grid, row) == chosen,
                label: format!("{}: {text}", finding.severity.text().get(language)),
                hint: Some(text.to_owned()),
                ..RowLook::default()
            }
        };
        let act = view.show(ui, grid, look, |grid, row, cell| {
            let Some(finding) = finding(grid, row) else {
                return;
            };
            match cell.column.key {
                "number" => {
                    let number = index(grid, row).map_or(0, |index| index + 1);
                    cell.text(&number.to_string());
                }
                "severity" => {
                    let (icon, color) = match finding.severity {
                        Severity::Error => (Icon::Error, theme.error),
                        Severity::Warning => (Icon::Error, theme.rule_ink),
                        Severity::Hint => (Icon::Remark, theme.ink_quiet),
                    };
                    let text = finding.severity.text().get(language);
                    sign_and_text(cell, icon, Some(color), text);
                }
                _ => cell.text(finding.text.get(language)),
            }
        });
        if let Some(text) = whole {
            let line = Stroke::new(stroke::LINE, theme.outline);
            let top = ui.cursor().top();
            ui.painter().hline(ui.max_rect().x_range(), top, line);
            ui.add_space(space::M);
            widgets::paragraph(ui, None, text, theme.ink, space::L);
        }
        let row = match act {
            None | Some(Act::Switch(_)) => return Done::default(),
            Some(Act::All) => return Done::select("replace", &findings.elements()),
            // One finding at a time: there is only one place to look at.
            Some(Act::Go { row, .. } | Act::Toggle(row) | Act::Open(row)) => row,
        };
        grid.go(row, false);
        let index = index(grid, row);
        index.map_or_else(Done::default, |index| findings.show(index, snapshot))
    }
}
