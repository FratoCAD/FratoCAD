//! The drawing list: every plan and part sheet with its state. Specification: `docs/specs/lists.md`.

use std::collections::BTreeSet;

use frato_command::{Cell, Column, CommandError, Language, Message, Table, Text};
use frato_lists::{Filter, ListTable};
use frato_timber::ElementId;
use serde::Deserialize;
use serde_json::{Value, json};

use super::Request;
use crate::building::without_plan;
use crate::lists::groups;
use crate::permit::Shared;
use crate::session::Session;
use crate::specs::t;

/// Its key among the lists.
pub(crate) const DRAWING_LIST: &str = "drawings";

const PLAN: Text = t("Plan", "Plan");
const PART_SHEET: Text = t("Part sheet", "Einzelteil");

const COLUMNS: [Column; 5] = [
    column("kind", "Drawing", "Zeichnung"),
    column("number", "Number", "Nummer"),
    column("name", "Name", "Name"),
    column("count", "Parts", "Teile"),
    column("state", "State", "Stand"),
];

const fn column(key: &'static str, en: &'static str, de: &'static str) -> Column {
    Column {
        key,
        label: t(en, de),
        unit: "",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Missing,
    /// It is kept in the drawing and was never printed.
    Unprinted,
    Unknown,
    Current,
    Stale,
}

impl State {
    fn key(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Unprinted => "not_printed",
            Self::Unknown => "unknown",
            Self::Current => "up_to_date",
            Self::Stale => "out_of_date",
        }
    }

    fn label(self) -> Text {
        match self {
            Self::Missing => t("not drawn yet", "noch nicht gezeichnet"),
            Self::Unprinted => t("not printed yet", "noch nicht gedruckt"),
            Self::Unknown => t("unknown", "unbekannt"),
            Self::Current => t("up to date", "aktuell"),
            Self::Stale => t("out of date", "veraltet"),
        }
    }
}

struct Line {
    kind: Text,
    number: String,
    name: String,
    ids: BTreeSet<ElementId>,
    state: State,
}

impl Line {
    fn cells(&self, language: Language) -> Vec<Cell> {
        let number = match self.number.parse() {
            Ok(number) => Cell::Integer(number),
            Err(_) if self.number.is_empty() => Cell::Empty,
            Err(_) => Cell::Text(self.number.clone()),
        };
        vec![
            Cell::Text(self.kind.get(language).to_owned()),
            number,
            Cell::Text(self.name.clone()),
            Cell::Integer(i64::try_from(self.ids.len()).unwrap_or(i64::MAX)),
            Cell::Text(self.state.label().get(language).to_owned()),
        ]
    }

    fn value(&self) -> Value {
        json!({
            "kind": if self.kind == PLAN { "plan" } else { "part" },
            "number": self.number,
            "name": self.name,
            "elements": self.ids.iter().map(|id| id.0).collect::<Vec<_>>(),
            "state": self.state.key(),
        })
    }
}

impl Session {
    /// The plans that are kept in the drawing, the other printed ones, then the elements that have none yet.
    fn plan_lines(&self) -> Vec<Line> {
        let shared = Shared::new(false);
        let doc = self.history.state();
        let kept = doc.drawings.iter().map(|own| {
            let request = self.drawing_request(own).ok();
            let is_printed = own.printed.is_some();
            let state = if is_printed {
                self.drawing_print_state(own, &shared)
            } else {
                State::Unprinted
            };
            let ids = request.as_ref().map(|own| self.plan_scope(&own.scope));
            Line {
                kind: PLAN,
                ids: ids.unwrap_or_default(),
                state,
                number: self.sheet_number(own),
                name: own.name.clone(),
            }
        });
        let mut lines: Vec<Line> = kept.collect();
        let printed = doc.printed_plans.iter();
        lines.extend(printed.map(|(key, printed)| {
            let mut line = Line {
                kind: PLAN,
                number: String::new(),
                name: key.clone(),
                ids: BTreeSet::new(),
                state: State::Stale,
            };
            // A newer version may know plans that this one does not.
            if let Ok(mut request) = Request::deserialize(&printed.request) {
                if printed.needs_storey() {
                    line.state = State::Unknown;
                } else {
                    let current = self.print_matches(key, printed, &mut request, &shared);
                    line.state = current.unwrap_or(State::Stale);
                    line.ids = self.plan_scope(&request.scope);
                }
                line.name = request.name;
                line.number = request.number;
            }
            line
        }));
        lines.extend(self.unprinted_elements(true).into_iter().map(|own| {
            let (number, name, ids) = own;
            Line {
                kind: PLAN,
                number: if number == 0 {
                    String::new()
                } else {
                    number.to_string()
                },
                name,
                ids,
                state: State::Missing,
            }
        }));
        lines
    }

    /// The drawings that show something of a storey and a group, or all, and the same for a caller that reads no table.
    pub(crate) fn drawing_table(
        &self,
        only: Option<&BTreeSet<ElementId>>,
        group: Option<&str>,
        language: Language,
    ) -> Result<(ListTable, Value, Vec<Message>), CommandError> {
        self.wait_for_solids()?;
        let mut lines = self.plan_lines();
        let model = &self.history.state().model;
        for own in self.part_sheets()? {
            let first = own.ids.first().and_then(|id| model.element(*id));
            lines.push(Line {
                kind: PART_SHEET,
                number: own
                    .number
                    .map(|number| number.to_string())
                    .unwrap_or_default(),
                name: first.map_or_else(String::new, |first| first.attributes.name.clone()),
                ids: own.ids.into_iter().collect(),
                state: own.state,
            });
        }
        let filter = Filter {
            groups: groups(group),
            ..Filter::default()
        };
        let mut to_go = self.history.state().elements_to_go();
        to_go.retain(|(_, parts)| {
            let mut plans = lines.iter().filter(|line| line.kind == PLAN);
            !plans.any(|line| line.ids == *parts)
        });
        let scope = if only.is_some() || !filter.groups.is_empty() {
            let (items, _) = self.list_items(only, language)?;
            let items = items.iter().filter(|item| filter.takes(item));
            let meant: BTreeSet<ElementId> = items.map(|item| ElementId(item.part.id)).collect();
            lines.retain(|line| !line.ids.is_disjoint(&meant));
            to_go.retain(|(_, parts)| !parts.is_disjoint(&meant));
            Some(meant)
        } else {
            None
        };
        let table = Table {
            columns: COLUMNS.to_vec(),
            rows: lines.iter().map(|line| line.cells(language)).collect(),
            totals: Vec::new(),
        };
        let mut table = ListTable::from(&table);
        table.title = Message::new("Drawings", "Zeichnungen");
        for (row, line) in table.rows.iter_mut().zip(&lines) {
            row.elements = line.ids.iter().map(|id| id.0).collect();
        }
        let count = |state| lines.iter().filter(|line| line.state == state).count();
        let [stale, missing] = [State::Stale, State::Missing].map(count);
        let note = Message::new(
            format!("{stale} out of date, {missing} not drawn yet."),
            format!("{stale} veraltet, {missing} noch nicht gezeichnet."),
        );
        let values = lines.iter().map(Line::value).collect::<Vec<_>>();
        let ids = lines
            .iter()
            .flat_map(|l| l.ids.iter().copied())
            .collect::<BTreeSet<_>>();
        let to_go = without_plan(to_go.into_iter().map(|(name, _)| name).collect());
        table.notes.extend(to_go);
        let mut notes = vec![note];
        table.notes.extend(self.roofs_without_plans(scope.as_ref()));
        notes.extend(table.notes.iter().cloned());
        notes.extend(self.history.state().output("all", ids).1);
        Ok((table, json!({ "drawings": values }), notes))
    }
}
