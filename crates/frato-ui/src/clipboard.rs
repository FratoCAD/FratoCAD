//! Parts in the clipboard of the system, see `docs/specs/catalogue.md`. egui knows the clipboard only by events:
//! somebody pressed Ctrl+C, or a text came with Ctrl+V.

use egui::{Context, Event};
use frato_command::CLIPBOARD_HEAD;

pub(crate) const COPY: &str = "clipboard.copy";
pub(crate) const PASTE: &str = "clipboard.paste";

/// What came of the events of a frame.
#[derive(Debug, Default)]
pub(crate) struct Taken {
    /// The chosen parts are to be copied.
    pub copies: bool,
    /// Parts that somebody wants to paste.
    pub pasted: Option<String>,
}

/// Takes the events that are about parts. Parts never go into a text field; all else is left to whoever
/// writes. `is_idle` says that nobody does.
pub(crate) fn take(ctx: &Context, is_idle: bool) -> Taken {
    let mut taken = Taken::default();
    let mut is_kept = |event: &mut Event| match event {
        Event::Copy if is_idle => {
            taken.copies = true;
            false
        }
        Event::Paste(text) if text.trim_start().starts_with(CLIPBOARD_HEAD) => {
            taken.pasted = Some(std::mem::take(text));
            false
        }
        _ => true,
    };
    ctx.input_mut(|input| input.events.retain_mut(&mut is_kept));
    taken
}
