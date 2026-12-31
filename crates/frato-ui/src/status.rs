use egui::{Align, Align2, CursorIcon, Layout, Rect, Role, Sense, Ui, Vec2, WidgetInfo, vec2};
use frato_command::{CommandSpec, Language};
use frato_geom::DVec3;

use crate::{
    drawing::{Pointer, scale},
    format,
    icons::{self, Icon},
    layout::SNAPS,
    snapshot::Snapshot,
    texts,
    theme::{self, Theme, space},
    widgets,
};

/// The lowest line of the window.
pub(crate) struct Status<'a> {
    pub snapshot: &'a Snapshot,
    /// Of how many elements the solids are finished, and how many there are.
    pub progress: Option<(usize, usize)>,
    /// What the last command did.
    pub last: Option<&'a str>,
    pub pointer: Option<DVec3>,
    /// A plan is open, and what lies under the pointer on it.
    pub plan: Option<Option<&'a Pointer>>,
    /// The commands whose switch is on.
    pub switched: &'a [&'static str],
    pub theme: &'a Theme,
    pub language: Language,
}

/// A switch for what the pointer snaps to.
const SWITCH: Vec2 = vec2(24.0, 20.0);

impl Status<'_> {
    /// Counts on the left, what the last command did beside them. On the right the switches for what
    /// the pointer snaps to, and the pointer's place before them, as it comes and goes. Returns the
    /// switch that was clicked.
    pub fn show(self, ui: &mut Ui) -> Option<CommandSpec> {
        let Self {
            snapshot,
            progress,
            last,
            pointer,
            plan,
            theme,
            language,
            ..
        } = self;
        let mut counts = vec![texts::elements(snapshot.elements.len(), language)];
        if !snapshot.selection.is_empty() {
            counts.push(texts::selected(snapshot.selection.len(), language));
        }
        let hidden = snapshot
            .elements
            .iter()
            .filter(|element| !element.visible)
            .count();
        if hidden > 0 && hidden == snapshot.elements.len() {
            // The empty view would look like an empty drawing.
            counts.push(texts::ALL_HIDDEN.get(language).to_owned());
        } else if hidden > 0 {
            counts.push(texts::hidden(hidden, language));
        }
        if let Some((done, all)) = progress {
            counts.push(texts::worked_out(done, all, language));
        }
        ui.spacing_mut().item_spacing.x = 0.0;
        let all = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(space::M);
            // What the pointer catches in the model says nothing about a plan.
            let chosen = if plan.is_some() {
                None
            } else {
                self.switches(ui)
            };
            entry(ui, texts::MILLIMETRES.get(language), theme);
            let coordinates: Vec<(char, f64)> = match (plan, pointer) {
                (Some(on_plan), _) => {
                    on_plan.map_or_else(Vec::new, |pointer| pointer.coordinates.clone())
                }
                (None, Some(point)) if point.is_finite() => {
                    vec![('x', point.x), ('y', point.y), ('z', point.z)]
                }
                _ => Vec::new(),
            };
            {
                for (axis, value) in coordinates.into_iter().rev() {
                    let (rect, _) = ui.allocate_exact_size(vec2(74.0, 18.0), Sense::hover());
                    let text = format!("{axis} {}", format::decimal(value, 1, language));
                    widgets::text_in(
                        ui.painter(),
                        rect,
                        Align2::LEFT_CENTER,
                        &text,
                        theme::small(),
                        theme.ink_quiet,
                    );
                }
            }
            if let Some(pointer) = plan.flatten() {
                let scale = scale(pointer.scale, language);
                ui.add_space(space::M);
                entry(ui, &format!("{}, {scale}", pointer.view), theme);
                ui.add_space(space::L);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add_space(space::L);
                entry(ui, &counts.join("  ·  "), theme);
                if let Some(last) = last {
                    ui.add_space(space::L);
                    entry(ui, last, theme);
                }
            });
            chosen
        });
        all.inner
    }

    fn switches(&self, ui: &mut Ui) -> Option<CommandSpec> {
        let specs = self.snapshot.specs.iter();
        let own: Vec<&CommandSpec> = specs.filter(|spec| spec.id.starts_with(SNAPS)).collect();
        if own.is_empty() {
            return None;
        }
        let mut chosen = None;
        for spec in own.into_iter().rev() {
            chosen = self.switch(ui, spec).or(chosen);
        }
        ui.add_space(space::S);
        entry(ui, texts::SNAP.get(self.language), self.theme);
        ui.add_space(space::XL);
        chosen
    }

    fn switch(&self, ui: &mut Ui, spec: &CommandSpec) -> Option<CommandSpec> {
        let Self {
            theme, language, ..
        } = *self;
        let on = self.switched.contains(&spec.id);
        let (rect, response) = ui.allocate_exact_size(SWITCH, Sense::click());
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, widgets::CORNER, theme.raised);
        }
        if response.has_focus() {
            widgets::focus_frame(painter, rect, theme);
        }
        let ink = if on {
            theme.ink
        } else {
            theme.ink_quiet.gamma_multiply(0.6)
        };
        let label = spec.label.get(language);
        let square = Rect::from_center_size(rect.center(), Vec2::splat(15.0));
        icons::paint(painter, square, Icon::of(spec.id, label), ink);
        if on {
            // The same sign as under the switches in the title.
            let bar = rect
                .with_min_y(rect.bottom() - space::HAIR)
                .shrink2(vec2(3.0, 0.0));
            painter.rect_filled(bar, 0, ink);
        }
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, label));
        let clicked = response.clicked();
        response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_ui(|ui| {
                let snapshot = self.snapshot;
                widgets::command_tip(ui, spec, label, snapshot, None, theme, language)
            });
        clicked.then_some(*spec)
    }
}

fn entry(ui: &mut Ui, text: &str, theme: &Theme) {
    let width = ui.available_width();
    let galley = widgets::cut_text(ui.painter(), text, theme::small(), theme.ink_quiet, width);
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    ui.painter().galley(rect.min, galley, theme.ink_quiet);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
}
