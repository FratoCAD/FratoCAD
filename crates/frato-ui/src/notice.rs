//! A text of the program about itself that can be copied: which graphics card draws, and what was
//! noted when it ended by accident.

use egui::{Align, Context, Label, Layout, RichText, ScrollArea};
use frato_command::{Language, Message, Text};

use crate::{
    dialogs, fit,
    theme::{self, Theme, space},
    widgets,
};

const LOOK: Text = Text::new("Show the note", "Notiz ansehen");
const NOT_NOW: Text = Text::new("Not now", "Jetzt nicht");
const COPY: Text = Text::new("Copy", "Kopieren");
const CLOSE: Text = Text::new("Close", "Schließen");

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub title: Message,
    /// What it is about, in a sentence or two.
    pub said: Message,
    /// The text that can be copied.
    pub text: Message,
    /// The text stays away until somebody wants to see it.
    pub is_folded: bool,
}

/// Shows it over the window. True once it is closed.
pub(crate) fn show(ctx: &Context, notice: &mut Notice, theme: &Theme, language: Language) -> bool {
    let mut is_done = false;
    let shown = dialogs::modal("frato notice", theme).show(ctx, |ui| {
        ui.set_width(fit::up_to(520.0, ctx.content_rect().width() - 60.0));
        let title = RichText::new(notice.title.get(language));
        ui.label(
            title
                .font(theme::strong(theme::text::INPUT))
                .color(theme.ink),
        );
        ui.add_space(space::S);
        let said = RichText::new(notice.said.get(language)).color(theme.ink_quiet);
        ui.add(Label::new(said).wrap());
        let text = notice.text.get(language);
        if !notice.is_folded {
            ui.add_space(space::L);
            let most = fit::within(ctx.content_rect().height() - 260.0, 80.0, 420.0);
            ScrollArea::vertical().max_height(most).show(ui, |ui| {
                let text = RichText::new(text).color(theme.ink);
                ui.add(Label::new(text).wrap().selectable(true));
            });
        }
        ui.add_space(space::XL);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (does, leaves) = if notice.is_folded {
                (LOOK, NOT_NOW)
            } else {
                (COPY, CLOSE)
            };
            let first = widgets::text_button(ui, theme, does.get(language), Some("Enter"), true);
            if ctx.memory(|memory| memory.focused()).is_none() {
                first.request_focus();
            }
            if first.clicked() {
                if notice.is_folded {
                    notice.is_folded = false;
                } else {
                    ctx.copy_text(text.to_owned());
                }
            }
            let last = widgets::text_button(ui, theme, leaves.get(language), Some("Esc"), false);
            is_done = last.clicked();
        });
    });
    is_done || shown.should_close()
}
