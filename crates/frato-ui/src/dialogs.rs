use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, TryRecvError, channel},
};

use egui::{Align, Context, CornerRadius, Frame, Id, Margin, Stroke};
use frato_command::{CommandHost, Language, Text};

use crate::{
    fit, texts,
    theme::{self, Theme, size, space, stroke},
    widgets,
};

/// What kind of file a dialog is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Model,
    Step,
    Ifc,
    /// A plan to lay under the model.
    Dxf,
    /// The model of an older program.
    Cadwork,
    /// A table for spreadsheet programs.
    Table,
    /// Drawings on paper.
    Sheet,
    Btlx,
    /// Triangles for viewers and 3D printers.
    Mesh,
    /// Groups of construction details.
    Details,
    /// The list of materials.
    Materials,
    Any,
    /// No file but a folder: that of the catalogue.
    Folder,
    /// The key set with somebody's own changes.
    Keys,
    /// The picture of a firm.
    Logo,
    /// A picture on a plan.
    Picture,
    /// Title blocks of one's own.
    TitleBlocks,
    /// Lists of one's own.
    Layouts,
    /// Presets of commands.
    Presets,
    /// The table of names and own fields.
    Names,
}

impl FileKind {
    pub(crate) fn of(command: &str) -> Self {
        match command {
            "file.open" | "file.save" | "file.insert" | "settings.template" => Self::Model,
            "settings.keys_save" | "settings.keys_load" => Self::Keys,
            "file.export_step" | "file.import_step" => Self::Step,
            "file.export_ifc" | "file.import_ifc" => Self::Ifc,
            "file.export_mesh" => Self::Mesh,
            "file.import_dxf" => Self::Dxf,
            "file.import_cadwork" => Self::Cadwork,
            "list.export"
            | "list.cutting"
            | "list.boards"
            | "list.insulation"
            | "list.hardware"
            | "list.sheathing_fasteners"
            | "list.assemblies"
            | "list.roof"
            | "list.windows"
            | "list.u_value"
            | "list.envelope"
            | "list.energy"
            | "list.element_screws" => Self::Table,
            "sheet.part" | "sheet.plan" | "sheet.plans" | "sheet.view" | "sheet.renew"
            | "sheet.ground_plan" | "sheet.permit" | "load.sheets" | "drawing.print" => Self::Sheet,
            "file.export_btlx" | "file.import_btlx" => Self::Btlx,
            "file.export_details" | "file.import_details" => Self::Details,
            "file.export_materials" | "file.import_materials" => Self::Materials,
            "file.export_titles" | "file.import_titles" => Self::TitleBlocks,
            "sheet.logo" => Self::Logo,
            "drawing.picture" => Self::Picture,
            CATALOG_FOLDER => Self::Folder,
            "file.export_layouts" | "file.import_layouts" => Self::Layouts,
            "file.export_presets" | "file.import_presets" => Self::Presets,
            "file.export_names" | "file.import_names" => Self::Names,
            _ => Self::Any,
        }
    }

    /// What the settings call this kind of file when they remember its folder.
    pub fn key(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Step => "step",
            Self::Ifc => "ifc",
            Self::Mesh => "mesh",
            Self::Dxf => "dxf",
            Self::Cadwork => "cadwork",
            Self::Table => "table",
            Self::Sheet => "sheet",
            Self::Btlx => "btlx",
            Self::Details => "details",
            Self::Materials => "materials",
            Self::Keys => "keys",
            Self::Logo => "logo",
            Self::Picture => "picture",
            Self::TitleBlocks => "title_blocks",
            Self::Layouts => "layouts",
            Self::Presets => "presets",
            Self::Names => "names",
            Self::Any => "any",
            Self::Folder => "folder",
        }
    }

    /// The endings a file of this kind can have; a name without one gets the first.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Model => &["frato"],
            Self::Step => &["step", "stp"],
            Self::Ifc => &["ifc"],
            Self::Mesh => &["glb", "stl"],
            Self::Dxf => &["dxf"],
            Self::Cadwork => &["3d", "3dc", "2d"],
            Self::Table => &["xlsx", "csv", "pdf"],
            Self::Sheet => &["pdf", "svg", "dxf"],
            Self::Btlx => &["btlx"],
            Self::Details => &["fratodetails"],
            Self::Materials => &["csv"],
            Self::Keys | Self::Layouts | Self::Presets | Self::Names | Self::TitleBlocks => {
                &["json"]
            }
            Self::Logo => &["png", "jpg", "jpeg", "svg"],
            Self::Picture => &["png", "jpg", "jpeg"],
            Self::Any | Self::Folder => &[],
        }
    }

    fn label(self) -> Text {
        match self {
            Self::Keys => Text::new("Keys of FratoCAD", "Tasten von FratoCAD"),
            Self::Model => Text::new("FratoCAD model", "FratoCAD-Modell"),
            Self::Step => Text::new("STEP file", "STEP-Datei"),
            Self::Ifc => Text::new("IFC file", "IFC-Datei"),
            Self::Mesh => Text::new("3D model (GLB or STL)", "3D-Modell (GLB oder STL)"),
            Self::Dxf => Text::new("DXF plan", "DXF-Plan"),
            Self::Cadwork => Text::new("cadwork file", "cadwork-Datei"),
            Self::Table => Text::new("Table (Excel, CSV or PDF)", "Tabelle (Excel, CSV oder PDF)"),
            Self::Sheet => Text::new("Drawing (PDF, SVG or DXF)", "Zeichnung (PDF, SVG oder DXF)"),
            Self::Btlx => Text::new("BTLx file", "BTLx-Datei"),
            Self::Details => Text::new("Details of FratoCAD", "Details von FratoCAD"),
            Self::Materials => Text::new("Materials (CSV)", "Materialien (CSV)"),
            Self::Logo => Text::new("Picture (PNG, JPEG or SVG)", "Bild (PNG, JPEG oder SVG)"),
            Self::Picture => Text::new("Picture (PNG or JPEG)", "Bild (PNG oder JPEG)"),
            Self::TitleBlocks => {
                Text::new("Title blocks of FratoCAD", "Schriftfelder von FratoCAD")
            }
            Self::Layouts => Text::new("Lists of FratoCAD", "Listen von FratoCAD"),
            Self::Presets => Text::new("Presets of FratoCAD", "Vorgaben von FratoCAD"),
            Self::Names => Text::new("Names of FratoCAD", "Namen von FratoCAD"),
            Self::Any => Text::new("All files", "Alle Dateien"),
            Self::Folder => Text::new("Folder", "Ordner"),
        }
    }
}

/// Whether the command reads a file that is there, rather than writing one.
pub(crate) fn reads(command: &str) -> bool {
    command == OPEN
        || command.starts_with("file.import")
        || matches!(
            command,
            "file.insert"
                | CATALOG_FOLDER
                | "settings.template"
                | "settings.keys_load"
                | "sheet.logo"
                | "drawing.picture"
        )
}

/// Whether an empty drawing becomes the one in the file that the command reads.
pub(crate) fn brings_drawing(command: &str) -> bool {
    let is_drawing = matches!(
        FileKind::of(command),
        FileKind::Model | FileKind::Step | FileKind::Ifc | FileKind::Dxf | FileKind::Cadwork
    );
    is_drawing && reads(command) && command != "settings.template"
}

/// Whether the answer is what one asks for, and a file only comes along if somebody names it.
pub(crate) fn answers_without_file(command: &str) -> bool {
    matches!(command, "list.u_value" | "list.envelope" | "list.energy")
}

const OPEN: &str = "file.open";
const CATALOG_FOLDER: &str = "catalog.folder";

/// The files that can be opened: the ending, the command that knows this kind of file, and the one
/// that opens it. Opening starts a new drawing; an IFC, STEP or BTLx file and details come into the one that is there.
const OPENED: [(&str, &str, &str); 10] = [
    ("frato", OPEN, OPEN),
    ("dxf", "file.import_dxf", OPEN),
    ("3d", "file.import_cadwork", OPEN),
    ("3dc", "file.import_cadwork", OPEN),
    ("2d", "file.import_cadwork", OPEN),
    ("btlx", "file.import_btlx", "file.import_btlx"),
    ("ifc", "file.import_ifc", "file.import_ifc"),
    ("step", "file.import_step", "file.import_step"),
    ("stp", "file.import_step", "file.import_step"),
    ("fratodetails", "file.import_details", "file.import_details"),
];

fn openers(host: &dyn CommandHost) -> impl Iterator<Item = (&'static str, &'static str)> {
    let knows = |command: &str| host.specs().iter().any(|spec| spec.id == command);
    let known = OPENED.into_iter().filter(move |(_, by, _)| knows(by));
    known.map(|(ending, _, command)| (ending, command))
}

/// The command that opens this file, by its ending; `None` if nothing here can read it.
pub fn opened_by(host: &dyn CommandHost, path: &Path) -> Option<&'static str> {
    let ending = path.extension()?;
    let mut openers = openers(host);
    let opener = openers.find(|(own, _)| ending.eq_ignore_ascii_case(own));
    opener.map(|(_, command)| command)
}

/// The endings of all files that can be opened.
pub fn openable(host: &dyn CommandHost) -> Vec<&'static str> {
    openers(host).map(|(ending, _)| ending).collect()
}

/// What the dialog asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRequest {
    pub kind: FileKind,
    /// For a new file rather than an existing one.
    pub save: bool,
    pub title: String,
    /// The endings that are shown; all files if it is empty.
    pub extensions: Vec<&'static str>,
    /// The name of the file type in the language of the window.
    pub kind_label: String,
    pub folder: Option<PathBuf>,
    pub file_name: Option<String>,
}

impl FileRequest {
    pub(crate) fn new(
        host: &dyn CommandHost,
        command: &str,
        title: &str,
        language: Language,
    ) -> Self {
        let kind = FileKind::of(command);
        let mut extensions = kind.extensions().to_vec();
        let mut label = kind.label();
        if command == OPEN {
            let openers = openers(host).filter(|(_, opener)| *opener == OPEN);
            extensions = openers.map(|(ending, _)| ending).collect();
            label = Text::new("Drawings and plans", "Zeichnungen und Pläne");
        }
        Self {
            kind,
            save: !reads(command),
            title: title.to_owned(),
            extensions,
            kind_label: label.get(language).to_owned(),
            folder: None,
            file_name: None,
        }
    }
}

/// How a file dialog ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileReply {
    Chosen(PathBuf),
    Cancelled,
    /// The dialog could not be shown.
    Failed,
}

/// Asks for file names. Tests bring their own.
pub trait FileDialogs {
    /// Opens the dialog and returns at once.
    fn ask(&mut self, request: FileRequest);

    /// The reply to the last question, once; `None` while the dialog is still open.
    fn reply(&mut self) -> Option<FileReply>;
}

/// The file dialogs of the operating system.
#[derive(Debug, Default)]
pub struct NativeDialogs {
    /// Carries the window the dialogs belong to.
    base: rfd::FileDialog,
    waiting: Option<Receiver<Option<PathBuf>>>,
}

impl NativeDialogs {
    pub fn new() -> Self {
        Self::default()
    }

    /// Dialogs that know their window stay in front of it.
    pub fn for_window<W>(window: &W) -> Self
    where
        W: raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle,
    {
        Self {
            base: rfd::FileDialog::new().set_parent(window),
            waiting: None,
        }
    }
}

impl FileDialogs for NativeDialogs {
    fn ask(&mut self, request: FileRequest) {
        let mut dialog = self.base.clone().set_title(&request.title);
        if !request.extensions.is_empty() {
            dialog = dialog.add_filter(&request.kind_label, &request.extensions);
        }
        if let Some(folder) = &request.folder {
            dialog = dialog.set_directory(folder);
        }
        if let Some(name) = &request.file_name {
            dialog = dialog.set_file_name(name);
        }
        let (sender, receiver) = channel();
        // Its own thread, because the dialog blocks and the window must go on drawing. If the
        // thread cannot start, the sender is gone and `reply` reports the failure.
        let _ = std::thread::Builder::new()
            .name("file dialog".to_owned())
            .spawn(move || {
                let chosen = if request.kind == FileKind::Folder {
                    dialog.pick_folder()
                } else if request.save {
                    dialog.save_file()
                } else {
                    dialog.pick_file()
                };
                let _ = sender.send(chosen);
            });
        self.waiting = Some(receiver);
    }

    fn reply(&mut self) -> Option<FileReply> {
        let reply = match self.waiting.as_ref()?.try_recv() {
            Ok(Some(path)) => FileReply::Chosen(path),
            Ok(None) => FileReply::Cancelled,
            Err(TryRecvError::Disconnected) => FileReply::Failed,
            Err(TryRecvError::Empty) => return None,
        };
        self.waiting = None;
        Some(reply)
    }
}

/// The answer to the question before unsaved work is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decision {
    Save,
    Discard,
    Cancel,
}

pub(crate) fn modal(id: &'static str, theme: &Theme) -> egui::Modal {
    let shade = match theme.shade {
        theme::Shade::Dark => 120,
        theme::Shade::Light => 70,
    };
    egui::Modal::new(Id::unique(id))
        .backdrop_color(egui::Color32::from_black_alpha(shade))
        .frame(
            Frame::new()
                .fill(theme.panel)
                .stroke(Stroke::new(stroke::LINE, theme.outline))
                .corner_radius(CornerRadius::same(size::CORNER))
                .inner_margin(Margin::same(18)),
        )
}

/// A dialog of the caller that looks and closes like all others: a title, what `add` draws, and a button that
/// ends it. Returns false when it is done. Tell the window meanwhile with [`Ui::set_covered`](crate::Ui::set_covered).
pub fn dialog(
    ctx: &Context,
    id: &'static str,
    title: &str,
    theme: &Theme,
    language: Language,
    add: impl FnOnce(&mut egui::Ui),
) -> bool {
    let mut is_open = true;
    let shown = modal(id, theme).show(ctx, |ui| {
        ui.set_width(fit::up_to(480.0, ctx.content_rect().width() - 60.0));
        let title = egui::RichText::new(title);
        let title = title.font(theme::strong(theme::text::INPUT));
        ui.label(title.color(theme.ink));
        ui.add_space(space::S);
        add(ui);
        ui.add_space(space::XL);
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            let done = texts::DONE.get(language);
            is_open = !widgets::text_button(ui, theme, done, Some("Esc"), true).clicked();
        });
    });
    is_open && !shown.should_close()
}

/// A box to tick, as everywhere in the window. Returns whether it was clicked, and what the pointer does to it
/// for a hint.
pub fn tick(
    ui: &mut egui::Ui,
    theme: &Theme,
    label: &str,
    on: &mut bool,
    can_change: bool,
) -> egui::Response {
    let mut response = widgets::checkbox(ui, theme, label, Some(*on), can_change);
    if can_change && response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response
}

pub(crate) fn unsaved_changes(
    ctx: &Context,
    file: &str,
    theme: &Theme,
    language: Language,
) -> Option<Decision> {
    let mut decision = None;
    let shown = modal("frato unsaved", theme).show(ctx, |ui| {
        ui.set_width(fit::up_to(400.0, ctx.content_rect().width() - 60.0));
        ui.label(
            egui::RichText::new(texts::SAVE_CHANGES.get(language))
                .font(theme::strong(theme::text::INPUT))
                .color(theme.ink),
        );
        ui.add_space(space::S);
        let message = texts::has_changes(file);
        let message = egui::RichText::new(message.get(language)).color(theme.ink);
        ui.add(egui::Label::new(message).wrap());
        ui.add_space(space::XL);
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            let label = texts::SAVE.get(language);
            let save = widgets::text_button(ui, theme, label, Some("Enter"), true);
            if save.clicked() {
                decision = Some(Decision::Save);
            }
            if ctx.memory(|memory| memory.focused()).is_none() {
                save.request_focus();
            }
            let label = texts::DO_NOT_SAVE.get(language);
            if widgets::text_button(ui, theme, label, None, false).clicked() {
                decision = Some(Decision::Discard);
            }
            let label = texts::CANCEL.get(language);
            if widgets::text_button(ui, theme, label, Some("Esc"), false).clicked() {
                decision = Some(Decision::Cancel);
            }
        });
    });
    if decision.is_none() && shown.should_close() {
        decision = Some(Decision::Cancel);
    }
    decision
}

/// Keeps the window quiet while a file dialog is open, and says where it may be.
pub(crate) fn dialog_is_open(ctx: &Context, theme: &Theme, language: Language) {
    let texts = [texts::FILE_DIALOG_OPEN, texts::FILE_DIALOG_HINT];
    modal("frato file dialog", theme).show(ctx, |ui| {
        say_what_is_awaited(texts, ui, theme, language);
    });
}

/// Says that the command goes on as soon as the solids are there. Returns whether somebody does not want it any more.
pub(crate) fn solids_are_built(ctx: &Context, theme: &Theme, language: Language) -> bool {
    let shown = modal("frato solids", theme).show(ctx, |ui| {
        say_what_is_awaited(
            [texts::SOLIDS_ARE_BUILT, texts::SOLIDS_HINT],
            ui,
            theme,
            language,
        );
        ui.add_space(space::XL);
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            let label = texts::CANCEL.get(language);
            widgets::text_button(ui, theme, label, Some("Esc"), false).clicked()
        })
        .inner
    });
    shown.inner || shown.should_close()
}

fn say_what_is_awaited(
    [title, hint]: [Text; 2],
    ui: &mut egui::Ui,
    theme: &Theme,
    language: Language,
) {
    ui.set_width(fit::up_to(280.0, ui.ctx().content_rect().width() - 60.0));
    ui.label(
        egui::RichText::new(title.get(language))
            .font(theme::strong(theme::text::TITLE))
            .color(theme.ink),
    );
    let hint = hint.get(language);
    ui.label(egui::RichText::new(hint).color(theme.ink_quiet));
}
