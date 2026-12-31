//! What people expect from any program: the list of recent files and the offer to take up work
//! again after a crash.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use egui::{Align, Context, Response, Sense, Ui, WidgetInfo, pos2, vec2};
use frato_command::{Language, Message, Text};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::{
    dialogs, fit,
    icons::{self, Icon},
    texts,
    theme::{self, Theme, size, space, stroke},
    widgets,
};

/// How many files the list remembers.
pub const MOST_RECENT: usize = 10;
/// Longest path that is kept, in characters.
const LONGEST_PATH: usize = 1_000;
/// Most folders that are kept, one for each kind of file.
const MOST_FOLDERS: usize = 16;

const fn text(en: &'static str, de: &'static str) -> Text {
    Text::new(en, de)
}

const RECENT: Text = text("Recent files", "Zuletzt benutzt");
const NO_RECENT: Text = text("No files yet", "Noch keine Dateien");
const CLEAR_RECENT: Text = text("Clear the list", "Liste leeren");
const MISSING: Text = text("not there any more", "nicht mehr vorhanden");
const FOUND: Text = text("Take up the work again?", "Arbeit wieder aufnehmen?");
const RESTORE: Text = text("Restore", "Wiederherstellen");
const DELETE: Text = text("Delete", "Löschen");
const LATER: Text = text("Later", "Später");

/// A drawing that was saved on the side while it was worked on, and the program ended without
/// saying goodbye.
#[derive(Debug, Clone, PartialEq)]
pub struct Recovered {
    /// Names the copy for the caller.
    pub id: String,
    /// The name of the drawing, or none if it never had a file.
    pub name: Option<String>,
    /// When the copy was written, in words for each language.
    pub when: Message,
    /// The file the drawing came from, if it had one.
    pub original: Option<PathBuf>,
}

/// What the person decided about a [`Recovered`] drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryAnswer {
    Restore(String),
    Delete(String),
    /// Ask again at the next start.
    Later(String),
}

impl RecoveryAnswer {
    pub fn id(&self) -> &str {
        match self {
            Self::Restore(id) | Self::Delete(id) | Self::Later(id) => id,
        }
    }
}

/// What was chosen in the list of recent files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RecentPick {
    Open(PathBuf),
    Clear,
}

// The settings

/// Puts a file at the top of the list; it appears only once and the list stays short.
pub(crate) fn push_recent(list: &mut Vec<PathBuf>, path: &Path) {
    list.retain(|own| own != path);
    list.insert(0, path.to_path_buf());
    list.truncate(MOST_RECENT);
}

fn is_plausible(path: &Path) -> bool {
    let text = path.as_os_str().to_string_lossy();
    let chars = text.chars().count();
    chars > 0 && chars <= LONGEST_PATH && !text.chars().any(char::is_control)
}

/// What a damaged file leaves of the list: the paths that make sense, each once.
pub(crate) fn repaired_recent(list: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in list.into_iter().filter(|path| is_plausible(path)) {
        if !kept.contains(&path) {
            kept.push(path);
        }
    }
    kept.truncate(MOST_RECENT);
    kept
}

pub(crate) fn repaired_folders(folders: BTreeMap<String, PathBuf>) -> BTreeMap<String, PathBuf> {
    folders
        .into_iter()
        .filter(|(key, path)| key.chars().count() <= 32 && is_plausible(path))
        .take(MOST_FOLDERS)
        .collect()
}

/// Reads a list of paths; an entry that is no text is left out and does not cost the others.
pub(crate) fn lenient_paths<'de, D: Deserializer<'de>>(
    source: D,
) -> Result<Vec<PathBuf>, D::Error> {
    let Value::Array(items) = Value::deserialize(source)? else {
        return Ok(Vec::new());
    };
    let text = |item: Value| match item {
        Value::String(text) => Some(PathBuf::from(text)),
        _ => None,
    };
    Ok(items.into_iter().filter_map(text).collect())
}

/// Reads the folders; one that is no text is left out.
pub(crate) fn lenient_folders<'de, D: Deserializer<'de>>(
    source: D,
) -> Result<BTreeMap<String, PathBuf>, D::Error> {
    let Value::Object(items) = Value::deserialize(source)? else {
        return Ok(BTreeMap::new());
    };
    let text = |(key, item): (String, Value)| match item {
        Value::String(text) => Some((key, PathBuf::from(text))),
        _ => None,
    };
    Ok(items.into_iter().filter_map(text).collect())
}

// The list of recent files

fn file_name(path: &Path) -> String {
    let name = path.file_name().map(|name| name.to_string_lossy());
    name.map_or_else(|| path.display().to_string(), |name| name.into_owned())
}

fn folder_of(path: &Path) -> String {
    let folder = path.parent().map(|folder| folder.display().to_string());
    folder.unwrap_or_default()
}

/// A small button with a chevron; it opens the list of the files used last.
pub(crate) fn recent_menu(
    ui: &mut Ui,
    theme: &Theme,
    recent: &[PathBuf],
    language: Language,
) -> Option<RecentPick> {
    let response = chevron(ui, theme, None, RECENT.get(language));
    let mut picked = None;
    egui::Popup::menu(&response)
        .align(egui::RectAlign::BOTTOM_START)
        .show(|ui| {
            picked = rows(ui, theme, recent, language);
        });
    picked
}

/// The button of a menu that belongs to the button beside it.
pub(crate) fn chevron(
    ui: &mut Ui,
    theme: &Theme,
    icon: Option<Icon>,
    label: &str,
) -> egui::Response {
    let width = if icon.is_some() { 42.0 } else { 22.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(width, size::BUTTON), Sense::click());
    let painter = ui.painter();
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    if response.hovered() || open {
        painter.rect_filled(rect, widgets::CORNER, theme.raised);
    }
    if response.has_focus() {
        widgets::focus_frame(painter, rect, theme);
    }
    if let Some(icon) = icon {
        let place = pos2(rect.left() + 15.0, rect.center().y);
        let square = egui::Rect::from_center_size(place, vec2(18.0, 18.0));
        icons::paint(painter, square, icon, theme.ink);
    }
    let middle = pos2(rect.right() - 11.0, rect.center().y);
    let line = egui::Stroke::new(stroke::ICON, theme.ink);
    painter.line_segment(
        [
            pos2(middle.x - 4.0, middle.y - 2.0),
            pos2(middle.x, middle.y + 2.0),
        ],
        line,
    );
    painter.line_segment(
        [
            pos2(middle.x, middle.y + 2.0),
            pos2(middle.x + 4.0, middle.y - 2.0),
        ],
        line,
    );
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, label));
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
}

fn rows(ui: &mut Ui, theme: &Theme, recent: &[PathBuf], language: Language) -> Option<RecentPick> {
    let width = 380.0;
    ui.set_min_width(width);
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut picked = None;
    if recent.is_empty() {
        let (rect, _) = ui.allocate_exact_size(vec2(width, size::BUTTON), Sense::hover());
        let inside = rect.shrink2(vec2(space::M, 0.0));
        let say = NO_RECENT.get(language);
        let place = egui::Align2::LEFT_CENTER;
        widgets::text_in(
            ui.painter(),
            inside,
            place,
            say,
            theme::body(),
            theme.ink_quiet,
        );
        return None;
    }
    for path in recent {
        let is_there = path.exists();
        let height = 40.0;
        let sense = if is_there {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
        if is_there && response.hovered() {
            ui.painter()
                .rect_filled(rect, widgets::CORNER, theme.raised);
        }
        if response.has_focus() {
            widgets::focus_frame(ui.painter(), rect, theme);
        }
        let inside = rect.shrink2(vec2(space::M, space::S));
        let name = file_name(path);
        let (ink, quiet) = if is_there {
            (theme.ink, theme.ink_quiet)
        } else {
            (theme.ink_quiet, theme.ink_quiet.gamma_multiply(0.7))
        };
        let top = inside.with_max_y(inside.center().y);
        widgets::text_in(
            ui.painter(),
            top,
            egui::Align2::LEFT_CENTER,
            &name,
            theme::body(),
            ink,
        );
        let below = inside.with_min_y(inside.center().y);
        let note = if is_there {
            folder_of(path)
        } else {
            format!("{} – {}", MISSING.get(language), folder_of(path))
        };
        widgets::text_in(
            ui.painter(),
            below,
            egui::Align2::LEFT_CENTER,
            &note,
            theme::small(),
            quiet,
        );
        let spoken = format!("{name}, {note}");
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, is_there, &spoken));
        if clicked(&response, is_there) {
            picked = Some(RecentPick::Open(path.clone()));
        }
    }
    ui.add_space(space::S);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, widgets::CORNER, theme.raised);
    }
    let inside = rect.shrink2(vec2(space::M, 0.0));
    let label = CLEAR_RECENT.get(language);
    widgets::text_in(
        ui.painter(),
        inside,
        egui::Align2::LEFT_CENTER,
        label,
        theme::body(),
        theme.ink_quiet,
    );
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, label));
    if response.clicked() {
        picked = Some(RecentPick::Clear);
    }
    picked
}

fn clicked(response: &Response, enabled: bool) -> bool {
    enabled && response.clicked()
}

// After a crash

/// The question about the first of the drawings found. The others follow one by one.
pub(crate) fn offer(
    ctx: &Context,
    found: &Recovered,
    more: usize,
    theme: &Theme,
    language: Language,
) -> Option<RecoveryAnswer> {
    let mut answer = None;
    let id = found.id.clone();
    let shown = dialogs::modal("frato recovery", theme).show(ctx, |ui| {
        ui.set_width(fit::up_to(440.0, ctx.content_rect().width() - 60.0));
        ui.label(
            egui::RichText::new(FOUND.get(language))
                .font(theme::strong(theme::text::INPUT))
                .color(theme.ink),
        );
        ui.add_space(space::S);
        let name = found
            .name
            .clone()
            .unwrap_or_else(|| texts::UNTITLED.get(language).to_owned());
        let said = match language {
            Language::English => format!(
                "The program ended unexpectedly. A copy of “{name}” from {} was kept.",
                found.when.get(language)
            ),
            Language::German => format!(
                "Das Programm wurde unerwartet beendet. Eine Kopie von „{name}“ vom {} blieb erhalten.",
                found.when.get(language)
            ),
        };
        ui.add(egui::Label::new(egui::RichText::new(said).color(theme.ink)).wrap());
        if let Some(original) = &found.original {
            let line = egui::RichText::new(original.display().to_string()).color(theme.ink_quiet);
            ui.add(egui::Label::new(line).wrap());
        }
        if more > 0 {
            let line = match language {
                Language::English => format!("{more} more after this one."),
                Language::German => format!("Danach noch {more} weitere."),
            };
            ui.label(egui::RichText::new(line).color(theme.ink_quiet));
        }
        ui.add_space(space::XL);
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            let restore = widgets::text_button(ui, theme, RESTORE.get(language), Some("Enter"), true);
            if restore.clicked() {
                answer = Some(RecoveryAnswer::Restore(id.clone()));
            }
            if ctx.memory(|memory| memory.focused()).is_none() {
                restore.request_focus();
            }
            if widgets::text_button(ui, theme, DELETE.get(language), None, false).clicked() {
                answer = Some(RecoveryAnswer::Delete(id.clone()));
            }
            if widgets::text_button(ui, theme, LATER.get(language), Some("Esc"), false).clicked() {
                answer = Some(RecoveryAnswer::Later(id.clone()));
            }
        });
    });
    if answer.is_none() && shown.should_close() {
        answer = Some(RecoveryAnswer::Later(found.id.clone()));
    }
    answer
}
