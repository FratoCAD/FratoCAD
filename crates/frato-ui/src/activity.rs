//! Something the caller does with the clicks in the viewport, such as measuring. The command bar shows
//! it like a command of its own, so that nobody has to guess what a click does now.

use frato_command::{Message, Text};
use frato_geom::DVec3;

/// How far a [`Step`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Done,
    /// The result that all others go with. It stays where there is no room for every step.
    Result,
    Now,
    ToCome,
}

/// One value of an [`Activity`]: a point that is asked for, or a result.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub label: Text,
    /// Empty as long as there is none.
    pub value: Message,
    pub progress: Progress,
    /// What a click on it puts into the clipboard.
    pub copies: Option<String>,
}

/// A question of an [`Activity`] with a few answers that all stand there, of which one counts.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// Comes back in [`crate::Output::chosen`] with the number of the answer.
    pub name: &'static str,
    pub label: Text,
    pub answers: Vec<Text>,
    pub on: Option<usize>,
    /// Shown as a list to open where there is little room. One that cannot be folded always stands there.
    pub folds: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Activity {
    /// The command that began it. Its button is marked meanwhile.
    pub command: &'static str,
    pub steps: Vec<Step>,
    /// They stand before the line in which one types, in the place of its name.
    pub choices: Vec<Choice>,
    /// What to do now.
    pub hint: Message,
    /// Whether it takes points, clicked or typed. What is typed comes back in [`crate::Output::point`].
    pub takes_points: bool,
    /// Whether Esc and Backspace take back the last click, and do not end it yet. They come back in
    /// [`crate::Output::taken_back`].
    pub goes_back: bool,
    /// Where `@100;0;0` and `x500` count from. Without it they count from the last point of a command.
    pub from: Option<DVec3>,
}
