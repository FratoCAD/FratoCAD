//! Everything that asks about a file: opening, saving, unsaved work, recovery and closing the window.

use std::fs::Metadata;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use egui::{Context, ViewportCommand};
use frato_command::{CommandHost, CommandSpec, Message, ParamKind, ParamSpec};
use serde_json::Value;

use super::Ui;
use super::running::{Next, Source, Task, Waiting, from};
use crate::comfort;
use crate::dialogs::{self, Decision, FileReply, FileRequest};
use crate::input;
use crate::notice;
use crate::notices::Level;
use crate::prompt::Request;
use crate::theme::Theme;
use crate::{texts, title};

impl Ui {
    /// Remembers the file the drawing has now: it goes to the top of the recent files, and its
    /// folder is where the next dialog starts.
    pub(super) fn note_file(&mut self) {
        let path = self.snapshot.document.path.clone();
        if path == self.known_path {
            return;
        }
        if let Some(path) = &path {
            comfort::push_recent(&mut self.settings.recent, path);
            self.remember_folder(dialogs::FileKind::Model, path);
        }
        self.known_path = path;
    }

    fn remember_folder(&mut self, kind: dialogs::FileKind, file: &std::path::Path) {
        if let Some(folder) = file
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
        {
            let folders = &mut self.settings.folders;
            folders.insert(kind.key().to_owned(), folder.to_path_buf());
        }
    }

    /// The question about a drawing found after a crash, then what the program says about itself.
    pub(super) fn ask_about_recovery(&mut self, ctx: &Context, theme: &Theme) {
        let language = self.settings.language;
        let Some(first) = self.recovery.first() else {
            if let Some(first) = self.about.first_mut()
                && notice::show(ctx, first, theme, language)
            {
                self.about.remove(0);
                ctx.request_repaint();
            }
            return;
        };
        let more = self.recovery.len() - 1;
        if let Some(answer) = comfort::offer(ctx, first, more, theme, language) {
            self.recovery.remove(0);
            self.answers.push(answer);
            ctx.request_repaint();
        }
    }

    pub(super) fn file_request(
        &self,
        host: &dyn CommandHost,
        spec: &CommandSpec,
        params: &Value,
    ) -> FileRequest {
        let language = self.settings.language;
        let mut request = FileRequest::new(host, spec.id, spec.label.get(language), language);
        let path = self.snapshot.document.path.as_deref();
        let of_document = path.and_then(|path| Some(path.parent()?.to_path_buf()));
        let remembered = self.settings.folders.get(request.kind.key()).cloned();
        let remembered = remembered.filter(|folder| folder.is_dir());
        // A drawing that has a file is saved next to it, and a new one is no part of the job before. Everything else goes
        // where it went last.
        request.folder = if request.kind == dialogs::FileKind::Model {
            let documents = self.documents.clone().filter(|_| request.save);
            of_document.or(documents).or(remembered)
        } else {
            remembered.or(of_document)
        };
        if request.save {
            let name = match request.kind {
                dialogs::FileKind::Keys => texts::KEYS.get(language).to_owned(),
                _ => title::drawing_name(&self.snapshot, language),
            };
            // The same drawing gives several lists.
            let layout = params.get("layout").and_then(Value::as_str);
            let list = layout.and_then(|id| self.snapshot.lists.iter().find(|list| list.id == id));
            let name = match list {
                Some(list) => format!("{name} {}", list.title.get(language)),
                None if spec.id.starts_with("list.") => {
                    let label = spec.label.get(language);
                    let title = label
                        .strip_suffix(" ausgeben")
                        .or_else(|| label.strip_prefix("Export "))
                        .unwrap_or(label);
                    format!("{name} {title}")
                }
                None => name,
            };
            request.file_name = Some(match request.kind.extensions().first() {
                Some(extension) => format!("{name}.{extension}"),
                None => name,
            });
        }
        request
    }

    /// Goes on once the question is answered or the file dialog is closed.
    pub(super) fn wait(&mut self, ctx: &Context, host: &mut dyn CommandHost, theme: &Theme) {
        let language = self.settings.language;
        match self.waiting.take() {
            None => {}
            Some(Waiting::Decision(next)) => {
                let file = title::file_name(&self.snapshot, language);
                match dialogs::unsaved_changes(ctx, &file, theme, language) {
                    None => self.waiting = Some(Waiting::Decision(next)),
                    Some(Decision::Save) => self.run(host, save(false), Some(next)),
                    Some(Decision::Discard) => match next {
                        Next::Run(mut task) => {
                            self.agree_to_loss(&mut task);
                            self.run(host, task, None);
                        }
                        Next::Close => {
                            self.closing = true;
                            self.given_up = Some(host.document().revision);
                        }
                    },
                    Some(Decision::Cancel) => self.give_up(Some(next)),
                }
                ctx.request_repaint();
            }
            // An agent works on while the window waits. No revision comes twice, not in another drawing either.
            Some(Waiting::Solids(task, meant)) if host.document().revision != meant => {
                self.notices
                    .add(Level::Remark, texts::DRAWING_CHANGED.into());
                self.give_up(Some(Next::Run(task)));
                ctx.request_repaint();
            }
            Some(Waiting::Solids(task, _)) if host.is_worked_out() => {
                self.run(host, task, None);
                ctx.request_repaint();
            }
            Some(Waiting::Solids(task, meant)) => {
                if dialogs::solids_are_built(ctx, theme, language) {
                    self.give_up(Some(Next::Run(task)));
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after_secs(0.1);
                    self.waiting = Some(Waiting::Solids(task, meant));
                }
            }
            Some(Waiting::File(mut task, next)) => match self.dialogs.reply() {
                None => {
                    dialogs::dialog_is_open(ctx, theme, language);
                    ctx.request_repaint_after_secs(0.1);
                    self.waiting = Some(Waiting::File(task, next));
                }
                Some(FileReply::Chosen(path)) => {
                    self.remember_folder(dialogs::FileKind::of(task.request.id), &path);
                    self.name_file(&mut task, path);
                    if self
                        .own_commands
                        .iter()
                        .any(|spec| spec.id == task.request.id)
                    {
                        self.start(host, task);
                    } else {
                        self.run(host, task, next);
                    }
                    ctx.request_repaint();
                }
                Some(reply) => {
                    if reply == FileReply::Failed {
                        self.notices.add(Level::Error, texts::NO_DIALOG.into());
                    }
                    self.give_up(Some(Next::Run(task)));
                    self.give_up(next);
                    ctx.request_repaint();
                }
            },
        }
    }

    /// The session throws unsaved changes away only if it is told so.
    fn agree_to_loss(&self, task: &mut Task) {
        let spec = self.snapshot.spec(task.request.id);
        let asks = |param: &ParamSpec| param.name == input::DISCARD;
        if spec.is_some_and(|spec| spec.params.iter().any(asks))
            && let Some(params) = task.request.params.as_object_mut()
        {
            params.insert(input::DISCARD.to_owned(), Value::Bool(true));
        }
    }

    /// Puts the chosen file into the command.
    fn name_file(&self, task: &mut Task, mut path: PathBuf) {
        let request = &mut task.request;
        let spec = self.snapshot.spec(request.id);
        let param = spec.copied().and_then(file_of);
        let kind = dialogs::FileKind::of(request.id);
        if !dialogs::reads(request.id)
            && path.extension().is_none()
            && let Some(extension) = kind.extensions().first()
        {
            path.set_extension(extension);
        }
        if let (Some(param), Some(params)) = (param, request.params.as_object_mut()) {
            let path = path.to_string_lossy().into_owned();
            params.insert(param.name.to_owned(), Value::String(path));
        }
    }

    /// Gives a file that was typed without its place one: beside the drawing, or among the documents while the
    /// drawing has no file. Without this it went to wherever the program was started from. Returns whether it did.
    pub(super) fn place_file(&self, request: &mut Request) -> bool {
        let spec = self.snapshot.spec(request.id).copied();
        let Some(param) = spec.and_then(file_of) else {
            return false;
        };
        let params = request.params.as_object_mut();
        let Some(Value::String(name)) = params.and_then(|params| params.get_mut(param.name)) else {
            return false;
        };
        let drawing = self.snapshot.document.path.as_deref();
        let folders = [
            drawing.and_then(Path::parent),
            self.documents.as_deref().filter(|_| drawing.is_none()),
            // What is read can also be there.
            self.documents
                .as_deref()
                .filter(|_| dialogs::reads(request.id)),
        ];
        let folders = folders.into_iter().flatten();
        let Some(whole) = placed(Path::new(name), folders, dialogs::reads(request.id)) else {
            return false;
        };
        *name = whole.to_string_lossy().into_owned();
        true
    }

    /// Somebody changed their mind about a command that was waiting.
    fn give_up(&mut self, next: Option<Next>) {
        self.lessons.give_up();
        if let Some(Next::Run(task)) = next
            && matches!(task.source, Source::Bar)
        {
            self.prompt.clear();
        }
    }

    /// Closes the window. It asks before if there are changes that are not saved.
    pub fn close(&mut self, host: &dyn CommandHost) {
        if host.document().modified {
            self.waiting = Some(Waiting::Decision(Next::Close));
        } else {
            self.closing = true;
        }
    }

    /// Whether it is decided that the window closes. Nothing may change the drawing any more.
    pub fn is_decided_to_close(&self) -> bool {
        self.closing
    }

    /// Whether somebody still has to answer: a file to choose, a question about changes. To close now would lose it.
    pub fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// Whether the window closes, or only waits for the answer about changes that are not saved.
    pub fn is_closing(&self) -> bool {
        let is_asked = matches!(
            self.waiting,
            Some(Waiting::Decision(Next::Close) | Waiting::File(_, Some(Next::Close)))
        );
        self.closing || is_asked
    }

    /// Asks before the window closes with changes that are not saved.
    pub(super) fn closing_time(&mut self, ctx: &Context, host: &dyn CommandHost) {
        let document = host.document();
        let is_lost = document.modified && self.given_up != Some(document.revision);
        if self.closing && !is_lost {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        // Something changed since it was decided, so the question comes again.
        let is_new = std::mem::take(&mut self.closing);
        let wants_to_close = ctx.input(|input| input.viewport().close_requested());
        if (wants_to_close || is_new) && document.modified {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if matches!(self.waiting, None | Some(Waiting::Solids(..))) {
                self.waiting = Some(Waiting::Decision(Next::Close));
            }
            ctx.request_repaint();
        }
    }
}

/// The whole path of a file of which only the name was given, in the first of these folders. What is to be read
/// lies in the first that has it, and stays as it is if none does. None if the path says its place itself.
fn placed<'a>(
    name: &Path,
    folders: impl Iterator<Item = &'a Path>,
    is_read: bool,
) -> Option<PathBuf> {
    let says_place = matches!(
        name.components().next(),
        None | Some(Component::Prefix(_) | Component::RootDir)
    );
    if says_place {
        return None;
    }
    // Without the dots that somebody typed, which would stand in every message.
    let mut folders = folders.map(|folder| folder.join(name).components().collect::<PathBuf>());
    folders.find(|file: &PathBuf| !is_read || file.exists())
}

/// The file that a command is to write, and how it was before.
pub(super) struct Written {
    path: PathBuf,
    before: Option<(SystemTime, u64)>,
}

impl Written {
    pub fn before(request: &Request, spec: &CommandSpec) -> Option<Self> {
        if dialogs::reads(request.id) {
            return None;
        }
        let path = request.params.get(file_of(*spec)?.name)?.as_str()?;
        let path = std::path::absolute(path).ok()?;
        let before = state_of(&path);
        Some(Self { path, before })
    }

    /// Says where the command wrote it. When it made several of it, an older file can have the name, and only their
    /// folder is certain.
    pub fn said(&self) -> Option<Message> {
        let now = state_of(&self.path);
        if now.is_some() && now != self.before {
            return Some(written_to(&self.path));
        }
        self.path.parent().map(written_to)
    }
}

fn state_of(path: &Path) -> Option<(SystemTime, u64)> {
    let file = std::fs::metadata(path).ok().filter(Metadata::is_file)?;
    Some((file.modified().ok()?, file.len()))
}

/// What is said about a file that was written, also by the commands of the caller.
pub fn written_to(path: &Path) -> Message {
    let place = path.display();
    Message::new(
        format!("Written to {place}"),
        format!("Gespeichert in {place}"),
    )
}

/// Opens a file that is named already.
pub(super) fn open_task(id: &'static str, path: PathBuf) -> Task {
    let request = Request {
        id,
        params: serde_json::json!({ "path": path }),
    };
    from(request, Source::Other)
}

/// The file that the command reads or writes.
pub(super) fn file_of(spec: CommandSpec) -> Option<&'static ParamSpec> {
    let mut params = spec.params.iter();
    params.find(|param| param.kind == ParamKind::Path)
}

pub(super) fn save(new_name: bool) -> Task {
    let request = Request {
        id: "file.save",
        params: Value::Object(serde_json::Map::new()),
    };
    Task {
        request,
        source: Source::Other,
        new_name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drawings of several parts become files with longer names, and an older file has the one that was typed.
    #[test]
    fn a_file_that_the_command_did_not_write_is_not_named() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("teil.svg");
        std::fs::write(&path, "old").unwrap();
        let before = state_of(&path);
        let written = Written { path, before };
        assert_eq!(written.said(), Some(written_to(folder.path())));
        std::fs::write(&written.path, "newer").unwrap();
        assert_eq!(written.said(), Some(written_to(&written.path)));
    }
}
