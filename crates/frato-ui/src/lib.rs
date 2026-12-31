//! The window of FratoCAD around the 3D viewport: command bar, tools, inspector, lists, messages
//! and theme. Where each of these areas lies is data, see [`Layout`].
//!
//! The window knows the model only through [`CommandHost`](frato_command::CommandHost), and every
//! change goes through a command. The caller draws the viewport:
//!
//! ```no_run
//! # fn frame(root: &mut egui::Ui, host: &mut dyn frato_command::CommandHost,
//! #          window: &mut frato_ui::Ui) {
//! let output = window.show(root, host, |viewport| {
//!     viewport.label("3D");
//! });
//! for (id, params) in output.invoked { /* commands the caller registered, such as views */ }
//! # }
//! ```
//!
//! What is clicked in the viewport goes to [`Ui::pick`] first; only if it returns false is the
//! click free for selecting. A click on a bolt goes to [`Ui::show_joint`], one on a construction aid
//! to [`Ui::choose_aids`]; what the window points to in the viewport is in [`Ui::marks`]. Before [`Ui::show`] the caller tells the window what it cannot see by
//! itself: [`Ui::model_changed`] when work in the background is done, [`Ui::set_dragging`] while a
//! drag in the viewport is running, [`Ui::set_activity`] while the clicks belong to something of the
//! caller, such as measuring, and [`Ui::view_rests`] with where the view looks. [`Ui::settings`] is what to save.

mod activity;
mod arrange;
mod at_point;
mod bar;
mod carried;
mod chosen;
mod clipboard;
mod comfort;
mod defaults;
mod dialogs;
mod drawing;
mod fit;
mod folding;
mod format;
mod grains;
mod icons;
pub mod input;
mod inspector;
mod keys;
mod layout;
mod lessons;
mod lists;
mod notice;
mod notices;
mod palette;
mod pointed;
mod prompt;
mod settings;
mod sheets;
mod snapshot;
mod sorting;
mod start;
mod status;
mod suggest;
mod swatch;
mod table;
mod texts;
pub mod theme;
mod title;
mod tools;
mod ui;
mod view_tabs;
mod walls;
mod widgets;
mod window;

pub use activity::{Activity, Choice, Progress, Step};
pub use carried::ActivePoint;
pub use chosen::Choose;
pub use comfort::{MOST_RECENT, Recovered, RecoveryAnswer};
pub use defaults::NewElements;
pub use dialogs::{
    FileDialogs, FileKind, FileReply, FileRequest, NativeDialogs, dialog, openable, opened_by, tick,
};
pub use fit::{place_within, within};
pub use icons::{Icon, paint as paint_icon};
pub use input::{Axis, places};
pub use inspector::Changing;
pub use keys::{KeyChoice, KeyEntry, KeyPlace, KeySet, keys_of};
pub use layout::{Area, Buttons, Content, Layout, Side, ToolGroup, WorkArea};
pub use lists::{ListChoice, ListTab, Spot};
pub use notice::Notice;
pub use settings::{
    OF_BARS, SettingAction, SettingChoice, SettingControl, SettingGroup, SettingRow, SettingTaker,
};
pub use ui::{Hold, LookAt, Marks, Output, Pick, Running, Settings, Tag, Ui, Wanted, written_to};
pub use window::{COMMANDS as WINDOW_COMMANDS, LESSONS};
