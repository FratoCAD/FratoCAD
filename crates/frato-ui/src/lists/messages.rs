//! What the program has said, to be read again after it is gone from the corner of the view.

use super::*;
use crate::notices::{Act, Level, Said};

impl Lists {
    pub(super) fn message_list(
        &mut self,
        ui: &mut Ui,
        messages: &[Said],
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let reveal = self.message_to_reveal.take();
        if messages.is_empty() {
            widgets::empty_state(ui, texts::NO_MESSAGES.get(language), theme);
            return Done::default();
        }
        let area = ui.available_rect_before_wrap();
        let list = ui.interact(area, ListTab::Messages.entry(), Sense::FOCUSABLE);
        list.widget_info(|| WidgetInfo::labeled(Role::Group, true, texts::MESSAGES.get(language)));
        let mut wanted = None;
        egui::ScrollArea::vertical()
            .id_salt("messages")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(space::M);
                for said in messages.iter().rev() {
                    let (icon, color, title) = match said.level {
                        Level::Error => (Icon::Error, theme.error, texts::ERROR),
                        Level::Warning => (Icon::Error, theme.error, texts::WARNING),
                        Level::Remark => (Icon::Remark, theme.ink_quiet, texts::REMARK),
                    };
                    let text = said.message.get(language);
                    let title = title.get(language);
                    let text = if said.count > 1 {
                        format!("{title} ×{}: {text}", said.count)
                    } else {
                        format!("{title}: {text}")
                    };
                    let top = ui.cursor().top();
                    widgets::paragraph(ui, Some((icon, color)), &text, theme.ink, space::L);
                    let left = space::L + 22.0;
                    let act = said.answers(ui, (true, None), theme, language, left);
                    wanted = act.or(wanted.take());
                    ui.add_space(space::M);
                    if reveal == Some(said.number) {
                        let at = pos2(ui.cursor().left(), top);
                        ui.scroll_to_rect(Rect::from_min_max(at, at), Some(egui::Align::TOP));
                    }
                }
            });
        match wanted {
            Some(Act::Run(request)) => Done {
                requests: vec![request],
                ..Done::default()
            },
            Some(Act::Show(parts)) => Done::show(&parts, None, snapshot),
            Some(Act::Type(_) | Act::Read(_)) | None => Done::default(),
        }
    }
}
