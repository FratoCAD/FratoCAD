//! The clipboard of the computer. It belongs to the person before the window: a run that somebody scripted, that takes a
//! picture or that serves an agent neither reads nor changes it, and copies parts within the program only.

use egui::{Context, Event, OutputCommand, RawInput};
use frato_command::CLIPBOARD_HEAD;

use crate::options::Options;

#[derive(Debug, Clone, Copy)]
pub struct SystemClipboard {
    is_open: bool,
}

impl SystemClipboard {
    pub fn of(options: &Options) -> Self {
        Self {
            is_open: options.has_person(),
        }
    }

    /// Before a frame. Answers the parts that were copied in another window when somebody comes back to this one, for the
    /// button and the word that paste them. They are read here and not asked of egui, which would answer as if
    /// somebody had pressed Ctrl+V. Anything else is not kept, and nobody wants to hear that it is no part.
    pub fn take_in(
        self,
        input: &mut RawInput,
        read: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        if !self.is_open {
            input
                .events
                .retain(|event| !matches!(event, Event::Paste(_) | Event::PasteImage(_)));
            return None;
        }
        let comes_back = input.events.contains(&Event::WindowFocused(true));
        let text = comes_back.then(read).flatten();
        text.filter(|text| text.starts_with(CLIPBOARD_HEAD))
    }

    /// After a frame, whoever wanted to copy something in it.
    pub fn give_out(self, ctx: &Context) {
        if !self.is_open {
            let is_copy = |command: &OutputCommand| {
                matches!(
                    command,
                    OutputCommand::CopyText(_) | OutputCommand::CopyImage(_)
                )
            };
            ctx.output_mut(|output| output.commands.retain(|command| !is_copy(command)));
        }
    }
}

pub fn read() -> Option<String> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.get_text())
        .ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::options::parse;

    #[test]
    fn only_a_person_before_the_window_has_the_clipboard_of_the_computer() {
        for (line, has_person) in [
            (&["a.frato"][..], true),
            (&["--picture", "p.png"], false),
            (&["--type", "merken\\n"], false),
            (&["--mcp"], false),
        ] {
            let options = parse(line.iter().map(|word| (*word).to_owned())).unwrap();
            let clipboard = SystemClipboard::of(&options);
            let mut input = RawInput {
                events: vec![Event::WindowFocused(true), Event::Paste("x".to_owned())],
                ..RawInput::default()
            };
            let mut is_read = false;
            let parts = clipboard.take_in(&mut input, || {
                is_read = true;
                Some(format!("{CLIPBOARD_HEAD}\nabc"))
            });
            let is_pasted = input.events.len() == 2;
            assert_eq!(
                (is_read, is_pasted, parts.is_some()),
                (has_person, has_person, has_person)
            );
            let mut output = Context::default().run_ui(input, |ui| {
                ui.ctx().copy_text("parts".to_owned());
                clipboard.give_out(ui.ctx());
            });
            output.textures_delta.clear();
            let copies = output.platform_output.commands.len();
            assert_eq!(copies, usize::from(has_person), "{line:?}");
        }
    }
}
