//! The construction aids with their measures, and the plans under the model with their layers.

use frato_command::{AidView, PlanLayerView, PlanView};
use frato_geom::DVec3;

use super::*;
use crate::table::SWITCH;

#[derive(Debug, Default)]
pub(super) struct Aids {
    grid: Grid,
    /// A plan, or one of its layers by its place.
    plan: Option<(u64, Option<usize>)>,
    fields: Fields,
}

/// One row. A plan is followed by its layers.
#[derive(Clone, Copy)]
enum Row<'a> {
    Aid(&'a AidView),
    Plan(&'a PlanView),
    Layer(&'a PlanView, usize, &'a PlanLayerView),
}

impl Row<'_> {
    fn plan_key(&self) -> Option<(u64, Option<usize>)> {
        match self {
            Self::Aid(_) => None,
            Self::Plan(plan) => Some((plan.id, None)),
            Self::Layer(plan, at, _) => Some((plan.id, Some(*at))),
        }
    }

    fn aid(&self) -> Option<u64> {
        match self {
            Self::Aid(aid) => Some(aid.id),
            Self::Plan(_) | Self::Layer(..) => None,
        }
    }

    fn label(&self, language: Language) -> String {
        match self {
            Self::Aid(aid) => format!("{} {}", chosen::aid_name(aid).get(language), aid.id),
            Self::Plan(plan) => format!("{} {}", texts::PLAN.get(language), plan.name),
            Self::Layer(_, _, layer) => format!("{} {}", texts::LAYER.get(language), layer.name),
        }
    }

    fn measures(&self, language: Language) -> String {
        let number = |value| format::decimal(value, 0, language);
        match self {
            Self::Aid(aid) => chosen::aid_measures(aid, language),
            Self::Plan(plan) => {
                let height = plan.origin[2];
                let height = format!(
                    "{} {} mm",
                    texts::HEIGHT_OF_PLAN.get(language),
                    number(height)
                );
                match size_of(plan) {
                    Some([x, y]) => format!("{} × {} mm, {height}", number(x), number(y)),
                    None => height,
                }
            }
            Self::Layer(_, _, layer) => texts::lines(layer.chains, language),
        }
    }

    /// Whether it can be seen; `None` for what has no switch.
    fn is_shown(&self) -> Option<bool> {
        match self {
            Self::Aid(_) => None,
            Self::Plan(plan) => Some(plan.visible),
            Self::Layer(_, _, layer) => Some(layer.shown),
        }
    }

    /// Shows what is hidden and hides what is shown.
    fn switch(&self) -> Option<Request> {
        match self {
            Self::Aid(_) => None,
            Self::Plan(plan) => Some(edit(plan, "visible", json!(!plan.visible))),
            Self::Layer(plan, at, _) => {
                let layers = plan.layers.iter().enumerate();
                let shown = layers.filter(|(own, layer)| layer.shown != (own == at));
                let shown: Vec<&str> = shown.map(|(_, layer)| layer.name.as_str()).collect();
                Some(edit(plan, "layers", json!(shown.join(";"))))
            }
        }
    }
}

fn edit(plan: &PlanView, key: &str, value: Value) -> Request {
    Request {
        id: "plan.edit",
        params: json!({ "plan": plan.id, key: value }),
    }
}

fn size_of(plan: &PlanView) -> Option<[f64; 2]> {
    let (low, high) = plan.extent?;
    Some([high[0] - low[0], high[1] - low[1]])
}

/// The middle of the plan in space, and how far it reaches from there.
fn place_of(plan: &PlanView) -> Option<(DVec3, f64)> {
    let (low, _) = plan.extent?;
    let [width, height] = size_of(plan)?;
    let (x, y) = (low[0] + width / 2.0, low[1] + height / 2.0);
    let axes = DVec3::from(plan.x) * x + DVec3::from(plan.y) * y;
    Some((DVec3::from(plan.origin) + axes, width.max(height) / 2.0))
}

impl Lists {
    pub(super) fn aid_list(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        chosen: &mut Chosen,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let mut rows: Vec<Row<'_>> = snapshot.aids.iter().map(Row::Aid).collect();
        for plan in &snapshot.plans {
            rows.push(Row::Plan(plan));
            let layers = plan.layers.iter().enumerate();
            rows.extend(layers.map(|(at, layer)| Row::Layer(plan, at, layer)));
        }
        if rows.is_empty() {
            widgets::empty_state(ui, texts::NO_AIDS.get(language), theme);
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
        let mut columns = vec![
            column("id", texts::RUNNING_NUMBER, 50.0, 0.0, true),
            column("kind", texts::KIND, 190.0, 1.0, false),
            column("measures", texts::MEASURES, 120.0, 2.0, false),
        ];
        if !snapshot.plans.is_empty() {
            columns.insert(1, column(SWITCH, texts::VISIBLE, 68.0, 0.0, false));
        }
        let own = &mut self.aids;
        // Either aids are chosen or a plan is.
        if !chosen.aids().is_empty() {
            own.plan = None;
        }
        let here = rows
            .iter()
            .find(|row| own.plan.is_some() && row.plan_key() == own.plan);
        let here = here.copied();
        own.plan = here.and_then(|row| row.plan_key());
        let grid = &mut own.grid;
        grid.header(ui, &columns, theme, language);
        let order = |row: &Row<'_>, key: &str| match (key, row) {
            ("kind", _) => (row.label(language), 0),
            (SWITCH, _) => (String::new(), usize::from(row.is_shown() == Some(true))),
            ("measures", Row::Layer(_, _, layer)) => (String::new(), layer.chains),
            _ => Default::default(),
        };
        grid.arrange(rows.len(), |a, b, key| match (rows.get(a), rows.get(b)) {
            (Some(a), Some(b)) => order(a, key).cmp(&order(b, key)),
            _ => Ordering::Equal,
        });
        let is_tree = grid.sort.is_none();
        let table = TableView {
            name: ListTab::Aids.name(),
            label: texts::AIDS.get(language),
            columns: &columns,
            footer: here.map_or(0.0, |_| own.fields.room(ui)),
            theme,
            language,
        };
        let row_of = |grid: &Grid, row: usize| rows.get(*grid.order.get(row)?).copied();
        let look = |grid: &Grid, row: usize| {
            let Some(row) = row_of(grid, row) else {
                return RowLook::default();
            };
            let is_aid_chosen = row.aid().is_some_and(|aid| chosen.aids().contains(&aid));
            let is_plan_chosen = here.is_some_and(|here| here.plan_key() == row.plan_key());
            let is_off = match row {
                Row::Layer(plan, _, layer) => !(plan.visible && layer.shown),
                row => row.is_shown() == Some(false),
            };
            RowLook {
                selected: is_aid_chosen || row.plan_key().is_some() && is_plan_chosen,
                quiet: is_off,
                label: row.label(language),
                ..RowLook::default()
            }
        };
        let act = table.show(ui, grid, look, |grid, row, cell| {
            let Some(row) = row_of(grid, row) else { return };
            match (cell.column.key, row) {
                ("id", Row::Aid(aid)) => cell.text(&aid.id.to_string()),
                ("id", Row::Plan(plan)) => cell.text(&plan.id.to_string()),
                ("id", Row::Layer(..)) => {}
                (SWITCH, row) => {
                    if let Some(shown) = row.is_shown() {
                        let icon = if shown { Icon::Eye } else { Icon::EyeOff };
                        let centre = pos2(cell.rect.left() + 10.0, cell.rect.center().y);
                        cell.icon(centre, icon, None);
                    }
                }
                ("kind", Row::Aid(aid)) => {
                    let icon = chosen::aid_icon(aid);
                    icon_and_text(cell, icon, chosen::aid_name(aid).get(language));
                }
                ("kind", Row::Plan(plan)) => icon_and_text(cell, Icon::Plan, &plan.name),
                ("kind", Row::Layer(_, _, layer)) => {
                    let indent = if is_tree { 18.0 } else { 0.0 };
                    let mut place = cell.from(cell.rect.left() + indent);
                    if let Some(colour) = names::colour(&layer.colour) {
                        place = place.from(place.swatch(colour).right() + 6.0);
                    }
                    place.text(&layer.name);
                }
                _ => cell.text(&row.measures(language)),
            }
        });
        let mut done = Done::default();
        let before = chosen.aids().to_vec();
        let mut choose = |ids: &[u64], mode: Choose| {
            chosen.choose_aids(ids, mode);
            // Either elements are selected or aids are chosen.
            if !snapshot.selection.is_empty() {
                done.requests.push(select("none", &[]));
            }
        };
        match act {
            None => {}
            Some(Act::All) => {
                let all: Vec<u64> = rows.iter().filter_map(Row::aid).collect();
                choose(&all, Choose::Only);
            }
            Some(Act::Switch(row) | Act::Toggle(row)) => {
                (grid.cursor, grid.anchor) = (row, row);
                let row = row_of(grid, row);
                if let Some(aid) = row.and_then(|row| row.aid()) {
                    let mode = if before.contains(&aid) {
                        Choose::Remove
                    } else {
                        Choose::Add
                    };
                    choose(&[aid], mode);
                } else {
                    done.requests.extend(row.and_then(|row| row.switch()));
                }
            }
            Some(Act::Go { row, .. } | Act::Open(row)) => {
                let extend = matches!(act, Some(Act::Go { extend: true, .. }));
                let range = grid.go(row, extend);
                own.plan = row_of(grid, row).and_then(|row| row.plan_key());
                let aids = range.filter_map(|row| row_of(grid, row)?.aid());
                let aids: Vec<u64> = aids.collect();
                if own.plan.is_none() || !before.is_empty() {
                    choose(&aids, Choose::Only);
                }
                if let (Some(Act::Open(_)), Some(Row::Plan(plan) | Row::Layer(plan, ..))) =
                    (&act, row_of(grid, row))
                {
                    done.look_at = place_of(plan).map(|place| LookAt {
                        elements: Vec::new(),
                        place: Some(place),
                    });
                }
            }
        }
        if let Some(row) = here {
            let changed = self.edit_plan(ui, row, snapshot, theme, language);
            done.requests.splice(0..0, changed);
        }
        done
    }

    /// What can be done with the plan or the layer that was chosen.
    fn edit_plan(
        &mut self,
        ui: &mut Ui,
        row: Row<'_>,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Option<Request> {
        let missed = &mut self.missed;
        self.aids.fields.below(ui, theme, |fields, ui| {
            let buttons = |ui: &mut Ui, all: &[(Text, Request)]| {
                let clicked = all.iter().filter(|(label, _)| {
                    widgets::text_button(ui, theme, label.get(language), None, false).clicked()
                });
                clicked.map(|(_, request)| request.clone()).last()
            };
            match row {
                Row::Aid(_) => None,
                Row::Layer(plan, _, layer) => {
                    let only = edit(plan, "layers", json!(layer.name));
                    let all = edit(plan, "layers", json!("*"));
                    buttons(ui, &[(texts::ONLY_LAYER, only), (texts::ALL_LAYERS, all)])
                }
                Row::Plan(plan) => {
                    let of = (texts::PLAN.get(language), plan.id);
                    let height = plan.origin[2];
                    let present = [
                        fields::text("name", texts::NAME, 170.0, &plan.name),
                        fields::measure("height", texts::HEIGHT_OF_PLAN, Some(height), language),
                    ];
                    let left = fields.show(ui, of, &present, theme, language);
                    let changed = left.and_then(|(key, text)| {
                        let of = ("plan.edit", key);
                        let value = fields.read(of, &text, (snapshot, language), missed)?;
                        Some(edit(plan, key, value))
                    });
                    let delete = Request {
                        id: "plan.delete",
                        params: json!({ "plan": plan.id }),
                    };
                    let clicked = buttons(
                        ui,
                        &[
                            (texts::ALL_LAYERS, edit(plan, "layers", json!("*"))),
                            (texts::NO_LAYERS, edit(plan, "layers", json!(""))),
                            (texts::DELETE_PLAN, delete),
                        ],
                    );
                    changed.or(clicked)
                }
            }
        })
    }
}
