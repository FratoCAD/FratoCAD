//! The commands of `docs/specs/commands.md`.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use frato_command::{
    CommandError, Language, Message, ObjectRef, Outcome, Text, colour, number, plural,
};
use frato_geom::{DVec3, Frame, Region};
use frato_timber::suggest::{
    self, BridleOptions, DovetailOptions, LapOptions, SpliceOptions, StepOptions, TenonOptions,
};
use frato_timber::{
    Element, ElementId, End, IssueKind, Joint, JointId, JointIssue, JointParams, Kind, Model,
    ModelError, Notch, PlaneCut, Role, Section, SteelProfile, TenonDirection, TenonShape,
};
use serde_json::{Value, json};

use crate::changing::{Keep, Measures, change_measures};
use crate::constructions::{Construction, drop_deleted, named};
use crate::doc::{Doc, FileDoc, Opened};
use crate::element_screws;
use crate::fit::{Fit, MOST_NAMED, names};
use crate::geometry::Geometry;
use crate::joints::{self, not_to_move, said, told};
use crate::lengthening::{Change, End as Moves, LengthTargets, REACHED, Target as LengthTarget};
use crate::measures::{self, NewMeasures};
use crate::modules::{self, Module};
use crate::needless;
use crate::onward::Line;
use crate::opening_numbers::say_counting;
use crate::pairing::{Method, OF_TENON, Target, clear_ridge, target};
use crate::params::{Args, Lookup, bad, inside_params, need, parse, shorten};
use crate::passed_by::{said_loss, say_passed, say_slipped, take_in};
use crate::presets::PRESET;
use crate::reason;
use crate::recesses;
use crate::references::Ties;
use crate::room_following::follow_rooms;
use crate::session::Session;
use crate::specs::{SPECS, tenon_direction};
use crate::stairwell;
use crate::taking::finished_span;
use crate::trimming;

/// A beam that gets longer by less than this stays as it is.
pub(crate) const LEAST_CHANGE: f64 = 1e-9;
/// A finished timber whose length differs by more than this has another one than was wanted.
const OFF: f64 = 0.01;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: Session::run_own,
    available: Session::check_own,
};

pub(crate) fn model_error(error: ModelError) -> CommandError {
    CommandError::Refused(Message::from(&error))
}

pub(crate) fn geometry_error(error: frato_geom::GeomError) -> CommandError {
    model_error(ModelError::Geometry(error))
}

pub(crate) fn refused(en: impl Into<String>, de: impl Into<String>) -> CommandError {
    CommandError::Refused(Message::new(en, de))
}

pub(crate) fn not_available(en: impl Into<String>, de: impl Into<String>) -> CommandError {
    CommandError::NotAvailable(Message::new(en, de))
}

pub(crate) fn nothing_selected() -> CommandError {
    not_available(
        "Nothing is selected. Select elements or name them.",
        "Es ist nichts ausgewählt. Hölzer wählen oder nennen.",
    )
}

pub(crate) fn suggestion(refusal: frato_timber::IssueKind) -> CommandError {
    CommandError::Refused(Message::from(&refusal))
}

/// Why two timbers get no joint.
pub(crate) fn apart(
    model: &frato_timber::Model,
    a: ElementId,
    b: ElementId,
    refusal: &frato_timber::IssueKind,
) -> CommandError {
    if let IssueKind::EndsBefore { end, gap: by } | IssueKind::GoesPast { end, by } = refusal {
        let is_short = matches!(refusal, IssueKind::EndsBefore { .. });
        let by = if is_short { *by } else { -by };
        return CommandError::Refused(trimming::too_far(model, a, b, *end, by));
    }
    CommandError::Refused(told(model, &[a, b], refusal))
}

/// The joint that is the same one at the same place.
fn already_there(model: &frato_timber::Model, params: &JointParams) -> Option<JointId> {
    let mut joints = model.joints();
    let there = joints.find(|joint| {
        // The place of a joint is at each of its pieces.
        let mut pieces = joint.pieces.iter().map(|piece| {
            let to_it = |id| if id == piece.of { piece.id } else { id };
            joint.params.remapped(&to_it)
        });
        joints::same_place(&joint.params, params)
            || pieces.any(|own| joints::same_place(&own, params))
    });
    there.map(|joint| joint.id)
}

/// That the joint is there already.
pub(crate) fn same_there(id: JointId) -> CommandError {
    refused(
        format!(
            "Joint {id} is the same joint at the same place already. Change it with joint.edit or release it first."
        ),
        format!(
            "Die Verbindung {id} ist schon dieselbe Verbindung an derselben Stelle. Mit ändern anpassen oder erst lösen."
        ),
    )
}

/// That the tenon can only be on the timber named second, and the line that names it first.
fn wrong_way_round(
    model: &frato_timber::Model,
    first: ElementId,
    second: ElementId,
    there: Option<JointId>,
    args: &Args,
) -> Message {
    let (named, other) = (model.called(first), model.called(second));
    if let Some(id) = there {
        return Message::new(
            format!(
                "{named} does not end at {other}, but {other} ends at {named}, and joint {id} is that tenon already. Change it with joint.edit or release it first."
            ),
            format!(
                "{named} trifft mit keinem Ende auf {other}, aber {other} auf {named}, und die Verbindung {id} ist dieser Zapfen schon. Mit ändern anpassen oder erst lösen."
            ),
        );
    }
    let label = Text::new("The other way round", "Umgekehrt");
    let mut line = Line::new("joint.tenon", label)
        .timber("guest", second)
        .timber("host", first);
    let told = [
        "thickness",
        "width",
        "length",
        "play",
        "radius",
        "offset_y",
        "offset_z",
    ];
    for name in told.into_iter().filter(|name| args.given(name)) {
        if let Some(value) = args.number(name) {
            line = line.with(name, value);
        }
    }
    let told = ["tenon_direction", "shape"];
    for name in told.into_iter().filter(|name| args.given(name)) {
        if let Some(value) = args.choice(name) {
            line = line.with(name, value);
        }
    }
    let (en, de) = line.quoted();
    let text = Message::new(
        format!(
            "{named} does not end at {other}, but {other} ends at {named}. The timber with the tenon is named first: {en}"
        ),
        format!(
            "{named} trifft mit keinem Ende auf {other}, aber {other} auf {named}. Das Holz mit dem Zapfen steht zuerst: {de}"
        ),
    );
    text.going_on(line)
}

impl Session {
    /// With `selection`, commands that work on the selection are also unavailable while nothing is
    /// selected; `execute` leaves that to the parameters, which may name the elements.
    pub(crate) fn check_available(&self, id: &str, selection: bool) -> Result<(), CommandError> {
        (modules::find(id)?.0.available)(self, id, selection)
    }

    /// Refuses while the drawing is empty.
    pub(crate) fn need_elements(&self) -> Result<(), CommandError> {
        match self.history.state().model.elements().next() {
            Some(_) => Ok(()),
            None => Err(not_available(
                "There are no elements yet.",
                "Es gibt noch keine Hölzer.",
            )),
        }
    }

    fn check_own(&self, id: &str, selection: bool) -> Result<(), CommandError> {
        let model = &self.history.state().model;
        // Asked for every command after every change, so only as many are counted as are needed.
        let need = |count: usize, en: &str, de: &str| {
            if model.elements().take(count).count() >= count {
                Ok(())
            } else {
                Err(not_available(en, de))
            }
        };
        match id {
            "edit.undo" if !self.history.can_undo() => Err(not_available(
                "There is nothing to undo.",
                "Es gibt nichts zurückzunehmen.",
            )),
            "edit.redo" if !self.history.can_redo() => Err(not_available(
                "There is nothing to redo.",
                "Es gibt nichts wiederherzustellen.",
            )),
            "edit.delete" | "edit.attributes" | "modify.move" | "modify.copy" | "modify.rotate"
            | "modify.length" | "modify.divide" | "edit.select_like" | "modify.split"
            | "modify.merge" | "modify.mirror"
                if selection && self.selection.is_empty() =>
            {
                Err(nothing_selected())
            }
            "edit.select" | "edit.show" | "modify.divide" | "edit.select_like" | "modify.split"
            | "modify.mirror" | "joint.end_cut" | "joint.plane_cut" | "joint.drill" => {
                self.need_elements()
            }
            "joint.trim" | "joint.tenon" | "joint.step" | "joint.dovetail" | "joint.splice"
            | "joint.bridle" | "joint.half_lap" | "joint.birdsmouth" | "joint.ridge"
            | "joint.notch" => need(
                2,
                "A joint needs two elements.",
                "Eine Verbindung braucht zwei Hölzer.",
            ),
            "modify.merge" => need(
                2,
                "Merging needs two beams.",
                "Zum Verschweißen braucht es zwei Balken.",
            ),
            "preset.delete" if self.history.state().presets.is_empty() => Err(not_available(
                "There are no presets yet.",
                "Es gibt noch keine Vorgaben.",
            )),
            "joint.edit" | "joint.delete" if model.joints().next().is_none() => Err(not_available(
                "There are no joints yet.",
                "Es gibt noch keine Verbindungen.",
            )),
            _ => Ok(()),
        }
    }

    /// What the parameter reader needs to know about the document as it is.
    pub(crate) fn lookup(&self) -> Lookup<'_> {
        let doc = self.history.state();
        Lookup {
            model: &doc.model,
            selection: &self.selection,
            presets: &doc.presets,
        }
    }

    /// What the command is given, and a remark on the language of its names.
    pub(crate) fn read_args(
        &mut self,
        id: &str,
        params: &Value,
    ) -> Result<(Args, Option<Message>), CommandError> {
        let (_, spec) = modules::find(id)?;
        self.check_available(id, false)?;
        let mut args = parse(
            spec,
            params,
            &self.lookup(),
            false,
            matches!(
                id,
                "edit.select"
                    | "edit.show"
                    | "assembly.select"
                    | "assembly.dissolve"
                    | "envelope.set"
                    | "building.mark"
                    | "wall.above"
                    | "wall.edit"
                    | "wall.divide"
                    | "floor.divide"
                    | "wall.frame"
                    | "wall.screws"
                    | "wall.delete"
                    | "roof.create"
                    | "roof.edit"
                    | "roof.frame"
                    | "roof.layers"
                    | "roof.divide"
                    | "roof.join"
                    | "roof.delete"
                    | "floor.create"
                    | "floor.edit"
                    | "floor.frame"
                    | "floor.delete"
                    | "stair.edit"
                    | "stair.parts"
                    | "stair.delete"
                    | "canopy.create"
                    | "canopy.edit"
                    | "canopy.delete"
                    | "railing.edit"
                    | "railing.delete"
                    | "timberwall.create"
                    | "timberwall.edit"
                    | "timberwall.opening"
                    | "timberwall.delete"
                    | "detail.save"
                    | "windows.edit"
                    | "windows.fit"
                    | "windows.outside"
                    | "windows.inside"
                    | "windows.delete"
                    | "detail.draw"
                    | "construction.dissolve"
                    | "construction.reset"
                    | "model.check"
                    | "list.check"
                    | "load.plan"
                    | "sheet.part"
                    | "sheet.plan"
                    | "sheet.plans"
                    | "drawing.new"
                    | "drawing.ground_plan"
                    | "drawing.view_add"
                    | "drawing.view_edit"
                    | "file.export_btlx"
            ),
        )
        .map_err(|error| crate::catalog_folder::input_error(spec, params, error))?;
        let kept = self.choose_language(id, &mut args);
        self.follow_joined(id, &mut args);
        Ok((args, kept))
    }

    pub(crate) fn run(&mut self, id: &str, params: &Value) -> Result<Outcome, CommandError> {
        let (args, kept) = self.read_args(id, params)?;
        let before_cut = matches!(id, "modify.split" | "modify.cut_up" | "joint.plane_cut")
            .then(|| self.history.snapshot());
        let run = modules::find(id)?.0.run;
        let mut outcome =
            self.capture_export(id, params, &args, |session| run(session, id, &args))?;
        if let Some(before) = before_cut
            && let Some(ids) = args.elements("elements")
        {
            Fit::say_cut_fields(
                &before,
                &self.history.state().model,
                ids,
                &mut outcome.notes,
            );
        }
        if let Some(note) = kept {
            self.told_names = Some(self.drawing());
            outcome.notes.push(note);
        }
        Ok(outcome)
    }

    fn run_own(&mut self, id: &str, args: &Args) -> Result<Outcome, CommandError> {
        match id {
            "file.new" => self.file_new(args),
            "file.open" => self.file_open(args),
            "file.save" => self.file_save(args),
            "edit.undo" => self.undo_redo(true),
            "edit.redo" => self.undo_redo(false),
            "edit.select" => self.select(args),
            "edit.delete" => self.delete(args),
            "edit.attributes" => self.attributes(args),
            "edit.show" => self.show(args),
            "beam.create" => self.create_beam(args, false),
            "beam.round" => self.create_beam(args, true),
            "panel.create" => self.create_panel(args),
            "modify.move" => self.modify_move(args),
            "modify.copy" => self.modify_copy(args),
            "modify.rotate" => self.modify_rotate(args),
            "modify.length" => self.modify_length(args),
            "modify.divide" => self.modify_divide(args),
            "modify.mirror" => self.modify_mirror(args),
            "modify.split" => self.modify_split(args),
            "modify.merge" => self.modify_merge(args),
            "panel.outline" => self.panel_outline(args),
            "panel.rectangle" => self.panel_rectangle(args),
            "edit.select_like" => self.select_like(args),
            "joint.plane_cut" => self.joint_plane_cut(args),
            "joint.notch" => self.joint_notch(args),
            "joint.end_cut" => self.joint_end_cut(args),
            "joint.trim" => self.joint_trim(args),
            "joint.tenon" => self.joint_tenon(args),
            "joint.step" => self.joint_step(args),
            "joint.dovetail" => self.joint_dovetail(args),
            "joint.splice" => self.joint_splice(args),
            "joint.bridle" => self.joint_bridle(args),
            "joint.half_lap" => self.joint_half_lap(args),
            "joint.birdsmouth" => self.joint_birdsmouth(args),
            "joint.ridge" => self.joint_ridge(args),
            "joint.drill" => self.joint_drill(args),
            "joint.edit" => self.joint_edit(args),
            "joint.delete" => self.joint_delete(args),
            "preset.save" => self.preset_save(args),
            "preset.delete" => self.preset_delete(args),
            other => Err(CommandError::Unknown(other.to_owned())),
        }
    }

    /// Runs one command as one undo step. `key` lets consecutive edits of the same thing share a
    /// step. A failure of `change` leaves the document as it was, and so does a measure that no timber has.
    pub(crate) fn edit(
        &mut self,
        name: Message,
        key: Option<String>,
        change: impl FnOnce(&mut Doc, &mut Outcome) -> Result<(), CommandError>,
    ) -> Result<Outcome, CommandError> {
        self.bring(name, key, |doc, outcome| {
            let before = doc.model.clone();
            change(doc, outcome)?;
            reason::check(&before, &doc.model)
        })
    }

    /// The same for what comes from a file or another drawing: its measures are taken as they are.
    pub(crate) fn bring(
        &mut self,
        name: Message,
        key: Option<String>,
        change: impl FnOnce(&mut Doc, &mut Outcome) -> Result<(), CommandError>,
    ) -> Result<Outcome, CommandError> {
        let before = self.history.snapshot();
        let mirrored = self.mirrored.take();
        let (hung, held) = (self.hung_by_hand(), self.held_dormers());
        let mut outcome = Outcome::default();
        let settle = |doc: &mut Doc| {
            doc.know_named();
            change(doc, &mut outcome)?;
            crate::roof_plan::ties::refresh(&before, doc, &mut outcome)?;
            if let Some(why) = crate::floor_limits::loaded(doc)
                && crate::floor_limits::loaded(&before).as_ref() != Some(&why)
            {
                return Err(CommandError::Refused(why));
            }
            crate::pegs::release(
                &before.model,
                &mut doc.model,
                &mut outcome.notes,
                &mut doc.receipts,
            )?;
            needless::go(&before, doc, &mut outcome.notes)?;
            doc.pieces_let_go(&before);
            // Pruning a file cannot recover missing points. An edit still has their
            // old places: settle them after all the joints and holes are final.
            let mut aids = std::mem::take(&mut doc.aids);
            let dimensions = aids.count_dimensions();
            doc.prune();
            crate::constructions::settle_edges(&before, doc);
            crate::constructions::gable_seats::say_lost(&before, doc, &mut outcome.notes);
            doc.keep_fixings(&before, &mut outcome.notes)?;
            finish_model_change(&before, doc, &mut outcome.notes)?;
            stairwell::say_posts(doc, &before.model, &mut outcome.notes);
            outcome.notes.extend(blind_now(&before.model, &doc.model));
            doc.settle_marks(&before)?;
            follow_rooms(&before, doc, &mut outcome.notes);
            doc.plans_follow_storeys();
            doc.plans_follow_names();
            outcome.notes.extend(say_passed(&before.model, doc));
            let mirror = mirrored.as_ref().map(|(ids, plane)| crate::tied::Mirrored {
                ids: ids.clone(),
                before: &before.model,
                after: &doc.model,
                point: plane.origin(),
                normal: plane.normal(),
            });
            let mut plans = aids.settle(
                &before,
                doc,
                mirror,
                &self.visibility,
                &mut outcome.notes,
                &self.engine.borrow(),
            );
            plans.apply(&mut doc.drawings);
            doc.aids = aids;
            let gone = dimensions.saturating_sub(doc.aids.count_dimensions());
            outcome.notes.extend(say_dimensions_gone(gone));
            for joint in doc.model.joints() {
                check_work(&doc.model, joint)?;
            }
            Ok::<_, CommandError>(plans)
        };
        // What follows from the change belongs to the same step, so that step stays open until the end.
        let step = key.as_deref().unwrap_or("settled");
        let apply = |doc: &mut Doc| {
            doc.receipts = Receipts::default();
            let result = settle(doc);
            let receipts = std::mem::take(&mut doc.receipts);
            result.map(|plans| (plans, receipts))
        };
        let (plans, receipts) = self.history.edit_merging(name.clone(), step, apply)?;
        self.part_sheets_go_over((&name, step), &before, &mut outcome.notes);
        self.part_sheets_turn((&name, step), &before, mirrored.as_ref());
        let after = self.history.snapshot();
        if !Arc::ptr_eq(&before, &after) {
            // What was undone cannot come back any more, and others may get its numbers.
            self.covers.retain(|id| before.contains(*id));
            record_changes(&before, &after, &mut outcome);
            receipts.say(&before, &after.model, &mut outcome);
            crate::roof_plate_clashes::say(&before, &after, &self.engine.borrow(), &mut outcome);
            self.clean_selection();
            self.document_changed();
            self.settle_lifts((name, step), &before, &mut outcome);
            outcome
                .notes
                .extend(plans.notice(&before, &after, &self.engine.borrow()));
            self.say_new_weights(&hung, &mut outcome.notes);
            self.say_let_go(&held, &mut outcome.notes);
            if self.told_counting != Some(self.drawing())
                && let Some(note) = say_counting(&before.constructions, &after.constructions)
            {
                self.told_counting = Some(self.drawing());
                outcome.notes.push(note);
            }
            if key.is_none() {
                self.history.end_merge();
            }
        }
        Ok(outcome)
    }

    // ---- file ----

    fn guard_unsaved(&self, args: &Args) -> Result<(), CommandError> {
        if self.history.modified() && args.flag("discard") != Some(true) {
            return Err(not_available(
                "There are unsaved changes. Save first, or pass discard: true to drop them.",
                "Es gibt ungespeicherte Änderungen. Erst speichern, oder mit discard: true verwerfen.",
            ));
        }
        Ok(())
    }

    fn file_new(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        if let Some(name) = args.text("catalog") {
            if self.history.modified() && args.flag("discard") != Some(true) {
                return Err(not_available(
                    "There are unsaved changes. Save or discard them first.",
                    "Es gibt ungespeicherte Änderungen. Erst speichern oder Änderungen verwerfen.",
                ));
            }
            return self.new_from_catalog(name);
        }
        self.guard_unsaved(args)?;
        let mut outcome = Outcome::default();
        let own = self.template_document().unwrap_or_else(|note| {
            outcome.notes.push(note);
            None
        });
        self.start_with(own.unwrap_or_default(), true, None);
        Ok(outcome)
    }

    /// Takes what a file held as the drawing. `path` is where saving writes it; without one, saving
    /// asks for a name.
    pub(crate) fn start_with(&mut self, opened: Opened, is_saved: bool, path: Option<PathBuf>) {
        let mut doc = opened.doc;
        doc.recover_ground_prints();
        self.history = if is_saved {
            frato_doc::History::new(doc)
        } else {
            frato_doc::History::new_unsaved(doc)
        };
        if let Some(file) = &path {
            self.last_folder = file.parent().map(PathBuf::from);
        }
        self.path = path;
        self.extras = opened.extras;
        self.rest = opened.rest;
        self.exports.reset();
        // Templates, catalogue parts and imports never seed export rows.
        self.rest.remove("exports");
        self.document_replaced(opened.hidden);
    }

    /// What the user's own template holds. Without a name of its own, so that it is never
    /// overwritten by saving.
    fn template_document(&self) -> Result<Option<Opened>, Message> {
        let Some(path) = &self.template else {
            return Ok(None);
        };
        let loaded = self.format.load::<FileDoc>(path).map_err(|error| {
            let reason = error.message();
            Message::new(
                format!(
                    "The template {} could not be used, so the drawing is empty: {}",
                    path.display(),
                    reason.en
                ),
                format!(
                    "Die Vorlage {} konnte nicht benutzt werden, die Zeichnung ist leer: {}",
                    path.display(),
                    reason.de
                ),
            )
        })?;
        let mut opened = Opened::of(loaded.package).0;
        opened.doc.project.begin_anew();
        opened.doc.energy = Default::default();
        Ok(Some(opened))
    }

    /// Takes a copy that was written while working as the drawing, with all its changes still
    /// unsaved, and with the name of the file it was a copy of (none if it never had one). Refused
    /// if there are changes in the session that would be lost.
    pub fn restore_copy(
        &mut self,
        copy: &std::path::Path,
        original: Option<PathBuf>,
    ) -> Result<(), Message> {
        if self.history.modified() {
            return Err(Message::new(
                "There are unsaved changes. Save first.",
                "Es gibt ungespeicherte Änderungen. Erst speichern.",
            ));
        }
        let loaded = self
            .format
            .load::<FileDoc>(copy)
            .map_err(|error| error.message().clone())?;
        let mut opened = Opened::of(loaded.package).0;
        let extra = opened.extras.remove(crate::session::RECOVERY_ROWS);
        opened.extras.remove(crate::session::RECOVERY_NOTE);
        let exports = opened.rest.remove("exports");
        self.start_with(opened, false, original);
        if let Some(bytes) = extra.filter(|bytes| bytes.len() <= 32 * 1024 * 1024)
            && let Ok(rows) = serde_json::from_slice::<Vec<frato_materials::Material>>(&bytes)
        {
            for mut row in rows
                .iter()
                .filter_map(|row| row.checked())
                .take(frato_materials::MAX_ROWS)
            {
                row.price = None;
                self.carried.insert(row.name.to_lowercase(), row);
            }
            self.folder_names.clear();
            self.weigh();
        }
        self.restore_export_base();
        self.read_exports(exports, &mut Vec::new());
        Ok(())
    }

    fn file_open(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.guard_unsaved(args)?;
        let path = PathBuf::from(need(args.text("path"), "path")?);
        if crate::plans::is_dxf(&path) || crate::plans::is_cadwork_plan(&path) {
            return self.open_plan(&path);
        }
        if crate::cadwork::kind_of(&path).is_some() {
            return self.open_cadwork(&path);
        }
        let (loaded, bytes) = if self.has_export_store() {
            self.format.load_with_bytes::<FileDoc>(&path)
        } else {
            self.format
                .load::<FileDoc>(&path)
                .map(|loaded| (loaded, Vec::new()))
        }
        .map_err(|error| CommandError::Refused(error.message().clone()))?;
        let (mut opened, mut notes) = Opened::with_remarks(loaded.package);
        let rows = opened.rest.remove("exports");
        let doc = &opened.doc;
        if doc
            .printed
            .values()
            .chain(doc.printed_plans.values().map(|p| &p.fingerprint))
            .chain(doc.drawings.iter().filter_map(|d| d.printed.as_ref()))
            .any(|mark| !mark.is_empty() && !mark.contains(':'))
        {
            notes.push(Message::new(
                "Older prints cannot be confirmed as current. Print again to be sure.",
                "Bei älteren Ausdrucken lässt sich nicht bestätigen, dass sie noch stimmen. Zur Sicherheit neu drucken.",
            ));
        }
        notes.append(&mut opened.remarks);
        let mut outcome = Outcome {
            notes,
            created: doc
                .model
                .elements()
                .map(|(id, _)| ObjectRef::Element(id.0))
                .chain(doc.model.joints().map(|j| ObjectRef::Joint(j.id.0)))
                .collect(),
            ..Outcome::default()
        };
        let part = self.catalog.holds(&path);
        self.start_with(opened, true, Some(path));
        if !part {
            self.read_exports(rows, &mut outcome.notes);
            self.recognise_exports(&bytes);
        }
        outcome
            .notes
            .extend(self.catalog.differences.iter().cloned());
        Ok(outcome)
    }

    fn file_save(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = match args.text("path") {
            Some(path) => PathBuf::from(path),
            None => self.path.clone().ok_or_else(|| {
                not_available(
                    "this drawing has no file yet; name one",
                    "Diese Zeichnung hat noch keine Datei; ein Dateiname fehlt",
                )
            })?,
        };
        let failed = |error: frato_io_native::Error| CommandError::Refused(error.message().clone());
        let (format, mut package) = self.package(false).map_err(CommandError::Refused)?;
        let part = self.catalog.holds(&path);
        let saving = (!part).then(|| self.prepare_exports(&path, &mut package.document));
        let bytes = format.to_bytes(&package).map_err(failed)?;
        if part {
            frato_io_native::write_file(&path, &bytes)
        } else {
            frato_io_native::write_file_keeping_previous(&path, &bytes)
        }
        .map_err(failed)?;
        self.history.mark_saved();
        self.last_folder = path.parent().map(PathBuf::from);
        self.path = Some(path);
        let mut outcome = Outcome {
            notes: self.catalog.differences.clone(),
            ..Outcome::default()
        };
        if let Some(saving) = saving {
            if !saving.conflicts.is_empty() {
                let rows = saving.conflicts.join("; ");
                outcome.notes.push(Message::new(
                    format!("These rows would write the same file. Kept their old paths; confirm again: {rows}"),
                    format!("Diese Zeilen würden dieselbe Datei schreiben. Alte Pfade beibehalten; erneut bestätigen: {rows}"),
                ));
            }
            if let Err(note) = self.saved_exports(saving, &bytes) {
                outcome.notes.push(note);
            }
        } else {
            self.exports.reset();
        }
        Ok(outcome)
    }

    // ---- edit ----

    fn undo_redo(&mut self, undo: bool) -> Result<Outcome, CommandError> {
        let before = self.history.snapshot();
        let name = if undo {
            self.history.undo()
        } else {
            self.history.redo()
        };
        let Some(name) = name else {
            return Err(not_available(
                "There is nothing to do.",
                "Es gibt nichts zu tun.",
            ));
        };
        let after = self.history.snapshot();
        let mut outcome = Outcome::default();
        record_changes(&before, &after, &mut outcome);
        outcome.notes.push(if undo {
            Message::new(
                format!("Undone: {}", name.en),
                format!("Zurückgenommen: {}", name.de),
            )
        } else {
            Message::new(
                format!("Done again: {}", name.en),
                format!("Wiederhergestellt: {}", name.de),
            )
        });
        self.clean_selection();
        self.document_changed();
        if !undo {
            // What a file brought in and hid is hidden when it comes again.
            let is_back = |id: &ElementId| after.contains(*id) && !before.contains(*id);
            let covers = self.covers.iter().copied().filter(is_back);
            let covers: BTreeSet<ElementId> = covers.collect();
            self.hide(covers);
        }
        Ok(outcome)
    }

    fn select(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let chosen = args.elements("elements").unwrap_or_default();
        let mode = need(args.choice("mode"), "mode")?;
        if args.given("filter") || args.given("rounds") || mode == "narrow" {
            let ids = self.select_by_value(args, mode)?;
            let mut outcome = self.set_selection(ids, mode, Vec::new());
            outcome.value = json!({"selected":self.selection.len()});
            let hidden = self
                .selection
                .iter()
                .filter(|id| self.visibility.is_hidden(**id))
                .count();
            if hidden > 0 {
                outcome.notes.push(Message::new(
                    format!(
                        "{hidden} of the selected parts {} hidden.",
                        plural(hidden, "is", "are")
                    ),
                    format!(
                        "Davon {} {hidden} ausgeblendet.",
                        plural(hidden, "ist", "sind")
                    ),
                ));
            }
            return Ok(outcome);
        }
        let storey = self.in_storey(args)?;
        let given = storey
            .clone()
            .unwrap_or_else(|| chosen.iter().copied().collect());
        let name = args.text("name").map(str::trim);
        let name = name.filter(|name| !name.is_empty());
        let filter = name.map(|_| "name").or(storey.as_ref().map(|_| "storey"));
        if let Some(filter) = filter.filter(|_| matches!(mode, "none" | "last")) {
            return Err(bad(
                filter,
                "a name or a storey does not go with this way of selecting",
                "Name und Geschoss passen nicht zu dieser Art zu wählen",
            ));
        }
        let named = match name {
            Some(name) => Some(self.with_name_like(args, name, &given)?),
            None => None,
        };
        // `wählen alle geschoss=EG` are all of this storey, and `wählen alle name=Pfette` all that are called so.
        let mode = match (mode, filter) {
            ("all", Some(_)) => "replace",
            _ => mode,
        };
        // What was selected before is not added, and only what was can be taken out.
        let count = named.as_ref().map(|named| match mode {
            "add" => named.difference(&self.selection).count(),
            "remove" => named.intersection(&self.selection).count(),
            _ => named.len(),
        });
        let given = self.expand_joined(&named.unwrap_or(given));
        let all = || {
            self.history
                .state()
                .model
                .elements()
                .map(|(id, _)| id)
                .collect::<BTreeSet<_>>()
        };
        let mut next = (*self.selection).clone();
        let model = &self.history.state().model;
        let earlier = if mode == "last" {
            self.selection.earlier(|id| model.element(*id).is_some())
        } else {
            Vec::new()
        };
        match mode {
            "add" => next.extend(given),
            "remove" => next.retain(|id| !given.contains(id)),
            "all" => next = all(),
            "none" => next.clear(),
            "last" if earlier.is_empty() => {
                return Err(refused(
                    "There is no earlier selection.",
                    "Es gibt keine vorige Auswahl.",
                ));
            }
            "last" => next = earlier.iter().copied().collect(),
            _ => next = given,
        }
        let mut outcome = self.set_selection(next, mode, earlier);
        if let (Some(name), Some(count)) = (name, count) {
            outcome.notes.push(called_so(name, count, mode));
        }
        Ok(outcome)
    }

    fn set_selection(
        &mut self,
        next: BTreeSet<ElementId>,
        mode: &str,
        earlier: Vec<ElementId>,
    ) -> Outcome {
        let mut outcome = Outcome::default();
        let order = self.selection.in_order();
        if next != *self.selection {
            outcome.changed = next
                .symmetric_difference(&self.selection)
                .map(|id| ObjectRef::Element(id.0))
                .collect();
            self.selection_changed();
        }
        // The order of the clicks counts, see `list.assign`.
        if mode == "last" {
            self.selection.go_back_to(earlier);
        } else if matches!(mode, "add" | "remove" | "narrow") {
            self.selection.change_to(next);
        } else {
            self.selection.start_with(next);
        }
        if outcome.changed.is_empty() && order != self.selection.in_order() {
            self.selection_ordered();
        }
        outcome
    }

    /// The elements with this text in their name, in any letter case: of the storey, of those that were given with it, or
    /// else of the whole drawing.
    fn with_name_like(
        &self,
        args: &Args,
        name: &str,
        given: &BTreeSet<ElementId>,
    ) -> Result<BTreeSet<ElementId>, CommandError> {
        let is_told = args.given("elements") || args.given("storey");
        // Capitals have no `ß`: `FUSSPFETTE` is the Fußpfette.
        let plain = |name: &str| name.to_lowercase().replace('ß', "ss");
        let wanted = plain(name);
        let elements = self.history.state().model.elements();
        let found = elements
            .filter(|(id, _)| !is_told || given.contains(id))
            .filter(|(_, element)| plain(&element.attributes.name).contains(&wanted));
        let found: BTreeSet<ElementId> = found.map(|(id, _)| id).collect();
        if found.is_empty() {
            let name = shorten(name);
            return Err(bad(
                "name",
                format!("no part is called “{name}” here"),
                format!("Kein Teil heißt hier „{name}“"),
            ));
        }
        Ok(found)
    }

    fn delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        self.edit(
            Message::new("Delete", "Löschen"),
            None,
            move |doc, outcome| {
                let before = doc.model.clone();
                let by_rule = doc.element_screws.by_rule();
                doc.constructions.hand_on(&doc.sawn, &before, &ids);
                let mut lost = Vec::new();
                for id in ids {
                    let name = doc.model.called(id);
                    let gone = doc.model.remove_element(id).map_err(model_error)?;
                    let joints = gone.joints.into_iter();
                    let joints = joints.filter(|joint| !by_rule.contains(&joint.id));
                    lost.extend(joints.map(|joint| (joint, name.clone())));
                }
                for (joint, name) in lost {
                    let loss = said_loss(&doc.model, &before, &joint);
                    outcome.notes.push(Message::new(
                        format!("Joint {} went with element {name}{}.", joint.id, loss.en),
                        format!(
                            "Die Verbindung {} ist mit dem Holz {name} entfallen{}.",
                            joint.id, loss.de
                        ),
                    ));
                    doc.receipts.named(&outcome.notes, [joint.id]);
                }
                drop_deleted(doc, &mut outcome.notes)?;
                say_smaller(&before, &doc.model, &by_rule, &mut outcome.notes);
                Ok(())
            },
        )
    }

    fn attributes(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        const FIELDS: [&str; 5] = ["name", "group", "subgroup", "material", "comment"];
        let given: Vec<(&'static str, String)> = FIELDS
            .iter()
            .filter_map(|field| args.text(field).map(|text| (*field, text.to_owned())))
            .collect();
        let auxiliary = args.flag("auxiliary");
        let bought = args.flag("bought");
        if bought == Some(true) && auxiliary == Some(false) {
            return Err(bad(
                "bought",
                "a bought part cannot also be a timber to make",
                "Ein Kaufteil kann nicht zugleich ein Holz zum Herstellen sein",
            ));
        }
        // Without a colour in it, the text takes the present one away.
        let (has_colour, new_colour) = (args.text("colour").is_some(), colour_of(args)?);
        let section = args.text("section").map(|text| {
            Measures::read(text).ok_or_else(|| {
                bad(
                    "section",
                    "write it like 140x140, d160 for round timbers, or 22 for panels",
                    "Querschnitt: so schreiben wie 140x140, ø160 bei Rundholz oder 22 bei Platten",
                )
            })
        });
        let section = section.transpose()?;
        let measures = NewMeasures::of(args)?;
        let has_measure = section.is_some() || measures.is_some();
        if given.is_empty() && !has_colour && auxiliary.or(bought).is_none() && !has_measure {
            return Err(bad(
                "name",
                "give at least one attribute to change",
                "Es fehlt mindestens ein Attribut zum Ändern",
            ));
        }
        let mut touched: Vec<&str> = given.iter().map(|(field, _)| *field).collect();
        if has_colour {
            touched.push("colour");
        }
        if auxiliary.is_some() {
            touched.push("auxiliary");
        }
        if bought.is_some() {
            touched.push("bought");
        }
        if section.is_some() {
            touched.push("section");
        }
        touched.extend(measures.iter().flat_map(NewMeasures::names));
        let name = if let [one] = touched.as_slice() {
            attribute_name(one)
        } else {
            Message::new("Change attributes", "Attribute ändern")
        };
        let mut sorted_ids = ids.clone();
        sorted_ids.sort();
        let key = format!(
            "attributes:{}:{}",
            sorted_ids
                .iter()
                .map(|id| id.0.to_string())
                .collect::<Vec<_>>()
                .join(","),
            touched.join(",")
        );
        // Two lengths, one after the other, are two steps, as with the commands for them.
        let key = measures.is_none().then_some(key);
        let geometry = measures.map(|_| {
            let geometry = self.with_engine(|engine| Arc::clone(engine.geometry()));
            geometry.ok_or_else(busy)
        });
        let geometry = geometry.transpose()?;
        self.edit(name, key, move |doc, outcome| {
            if let Some(measures) = &section {
                change_measures(doc, &ids, measures, Keep::Named("axis"), outcome)?;
            }
            if let Some((new, geometry)) = measures.zip(geometry) {
                measures::give(doc, geometry.as_ref(), &ids, &new, outcome)?;
            }
            let were_bought = doc.bought();
            for id in ids {
                let mut element = doc
                    .model
                    .element(id)
                    .cloned()
                    .ok_or_else(|| model_error(ModelError::UnknownElement(id)))?;
                for (field, text) in &given {
                    let target = match *field {
                        "name" => &mut element.attributes.name,
                        "group" => &mut element.attributes.group,
                        "subgroup" => &mut element.attributes.subgroup,
                        "material" => &mut element.attributes.material,
                        _ => &mut element.attributes.comment,
                    };
                    if *field == "material" {
                        *target = crate::usual_workshop::material_name(text).to_owned();
                    } else {
                        target.clone_from(text);
                    }
                }
                if has_colour {
                    element.attributes.colour = new_colour;
                }
                if let Some(flag) = auxiliary {
                    element.role = if flag {
                        Role::Auxiliary
                    } else {
                        Role::Production
                    };
                    element.is_bought = false;
                    element.is_role_given = true;
                }
                match bought {
                    Some(true) => {
                        element.role = Role::Auxiliary;
                        element.is_bought = true;
                        element.is_role_given = true;
                    }
                    // What is not bought any more is to be made. A hidden timber was never bought and stays hidden.
                    Some(false) if auxiliary.is_none() && were_bought.contains(&id) => {
                        element.role = Role::Production;
                        element.is_bought = false;
                        element.is_role_given = true;
                    }
                    _ => {}
                }
                doc.model
                    .replace_element(id, element)
                    .map_err(model_error)?;
            }
            Ok(())
        })
    }

    /// Not an edit of the document: see [`crate::visibility`].
    fn show(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let named = match (self.in_storey(args)?, self.with_value(args)?) {
            (Some(storey), Some(value)) => {
                let both: BTreeSet<ElementId> = storey.intersection(&value).copied().collect();
                if both.is_empty() {
                    return Err(bad(
                        "value",
                        "no element of this storey has this value",
                        "In diesem Geschoss hat kein Holz diesen Wert",
                    ));
                }
                Some(both)
            }
            (storey, value) => storey.or(value),
        };
        let mode = match need(args.choice("mode"), "mode")? {
            "hide" if named.is_some() && !args.given("mode") => "isolate",
            mode => mode,
        };
        let chosen = args.elements("elements").unwrap_or_default();
        let ids: BTreeSet<ElementId> = named.unwrap_or_else(|| chosen.iter().copied().collect());
        if ids.is_empty() && matches!(mode, "hide" | "isolate" | "show") {
            return Err(nothing_selected());
        }
        let before = self.visibility.hidden().clone();
        let guests = self.visibility.guests().clone();
        match mode {
            "all" => self.visibility.set_with(BTreeSet::new(), BTreeSet::new()),
            "show" => {
                // What somebody shows by name belongs to it.
                self.visibility.set_with(
                    before.difference(&ids).copied().collect(),
                    guests.difference(&ids).copied().collect(),
                );
            }
            "isolate" => {
                let model = &self.history.state().model;
                let others = model.elements().map(|(id, _)| id);
                self.visibility.set_with(
                    others.filter(|id| !ids.contains(id)).collect(),
                    BTreeSet::new(),
                );
            }
            "back" if !self.visibility.go_back() => {
                return Err(not_available(
                    "There is no earlier view.",
                    "Es gibt keinen früheren Zustand.",
                ));
            }
            "forward" if !self.visibility.go_forward() => {
                return Err(not_available(
                    "There is no later view.",
                    "Es gibt keinen späteren Zustand.",
                ));
            }
            "back" | "forward" => {}
            _ => self.visibility.set(before.union(&ids).copied().collect()),
        }
        Ok(self.visibility_outcome(&before, &guests))
    }

    /// A guest can enter the bill without changing what is drawn. A hidden guest changes both sets, but only once.
    pub(crate) fn visibility_outcome(
        &mut self,
        hidden: &BTreeSet<ElementId>,
        guests: &BTreeSet<ElementId>,
    ) -> Outcome {
        let mut changed: Vec<_> = hidden
            .symmetric_difference(self.visibility.hidden())
            .map(|id| ObjectRef::Element(id.0))
            .collect();
        if guests != self.visibility.guests() {
            changed.extend(
                guests
                    .symmetric_difference(self.visibility.guests())
                    .map(|id| ObjectRef::Element(id.0)),
            );
            changed.sort_unstable();
            changed.dedup();
        }
        if !changed.is_empty() {
            self.revision += 1;
            self.scene_revision += 1;
        }
        Outcome {
            changed,
            ..Outcome::default()
        }
    }

    // ---- create ----

    /// How the timber would lie that this command draws with these values: its corner with the length, width and
    /// height, for a picture before the command runs. None for other commands and while something is missing.
    pub fn would_lie(&self, id: &str, params: &Value) -> Option<(Frame, DVec3)> {
        if !["beam.create", "beam.round", "beam.steel"].contains(&id) {
            return None;
        }
        let (_, spec) = modules::find(id).ok()?;
        // The profile of a steel beam is asked for last, and has nothing that is usual.
        let is_steel = id == "beam.steel";
        let args = parse(spec, params, &self.lookup(), is_steel, false).ok()?;
        let (frame, length) = lying(&args).ok()?;
        let (width, height) = match id {
            "beam.create" => match section_of(&args, self.like(&args).ok()?.as_ref()).ok()? {
                Section::Rect { width, height } => (width, height),
                Section::Round { .. } => return None,
            },
            "beam.round" => args.number("diameter").map(|size| (size, size))?,
            _ => {
                let profile = args.text("profile").map(SteelProfile::read);
                profile.map_or(Some((100.0, 100.0)), |own| own.ok().map(|own| own.size()))?
            }
        };
        let is_solid = width > 0.0 && height > 0.0;
        is_solid.then_some((frame, DVec3::new(length, width, height)))
    }

    fn create_beam(&mut self, args: &Args, round: bool) -> Result<Outcome, CommandError> {
        let (frame, length) = lying(args)?;
        let like = self.like(args)?;
        let section = if round {
            Section::Round {
                diameter: need(args.number("diameter"), "diameter")?,
            }
        } else {
            section_of(args, like.as_ref())?
        };
        let mut element = Element::beam(frame, section, length).map_err(model_error)?;
        self.take_workshop_attributes(&mut element, args, like.as_ref())?;
        let name = if round {
            Message::new("Create round timber", "Rundholz anlegen")
        } else {
            Message::new("Create beam", "Balken anlegen")
        };
        self.edit(name, None, move |doc, outcome| {
            add_beam(doc, element, outcome)
        })
    }

    pub(crate) fn take_workshop_attributes(
        &self,
        element: &mut Element,
        args: &Args,
        like: Option<&Element>,
    ) -> Result<(), CommandError> {
        take_attributes(element, args, like)?;
        let material = &mut element.attributes.material;
        if args.given("material") {
            *material = crate::usual_workshop::material_name(material).to_owned();
        } else if like.is_none() {
            let usual = self.usual::<crate::UsualMaterials>();
            let name = match &element.kind {
                Kind::Panel { .. } => &usual.panel,
                _ => &usual.timber,
            };
            *material = crate::usual_workshop::material_name(name).to_owned();
        }
        Ok(())
    }

    fn create_panel(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let origin = need(args.vector("origin"), "origin")?;
        let like = self.like(args)?;
        let (like_extent, like_thickness) = match like.as_ref().map(|e| &e.kind) {
            Some(Kind::Panel { outline, thickness }) => {
                (Some(panel_extent(outline)), Some(*thickness))
            }
            Some(Kind::Beam { .. } | Kind::Body(_)) => {
                return Err(bad("like", "must be a panel", "muss eine Platte sein"));
            }
            None => (None, None),
        };
        let size = |name: &str, from_like: Option<f64>| match from_like {
            Some(value) if !args.given(name) => Ok(value),
            _ => need(args.number(name), name),
        };
        let length = size("length", like_extent.map(|e| e.0))?;
        let width = size("width", like_extent.map(|e| e.1))?;
        let thickness = match like_thickness {
            Some(own) if !args.given("thickness") => own,
            _ => self.usual::<crate::UsualPanels>().thickness(args),
        };
        let frame = Frame::new(origin, DVec3::X, DVec3::Y).map_err(geometry_error)?;
        let outline = Region::rectangle(length, width).map_err(geometry_error)?;
        let mut element = Element::panel(frame, outline, thickness).map_err(model_error)?;
        self.take_workshop_attributes(&mut element, args, like.as_ref())?;
        self.edit(
            Message::new("Create panel", "Platte anlegen"),
            None,
            move |doc, outcome| {
                let id = doc.model.add_element(element).map_err(model_error)?;
                outcome.value = json!({ "element": id.0 });
                Ok(())
            },
        )
    }

    /// The element named by `like`, if any.
    pub(crate) fn like(&self, args: &Args) -> Result<Option<Element>, CommandError> {
        match args.element("like") {
            Some(id) => self
                .history
                .state()
                .model
                .element(id)
                .cloned()
                .map(Some)
                .ok_or_else(|| model_error(ModelError::UnknownElement(id))),
            None => Ok(None),
        }
    }

    // ---- modify ----

    fn modify_length(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        if args.flag("visible") == Some(true) {
            let others = ["end", "near", "by", "to", "length"];
            if let Some(name) = others.into_iter().find(|name| args.given(name)) {
                return Err(bad(
                    name,
                    "`visible` moves both ends to where the timber can be seen to end, so there is nothing else to say",
                    "Mit „sichtbar“ gehen beide Enden dorthin, wo das Holz sichtbar aufhört, mehr ist nicht zu sagen",
                ));
            }
            return self.visible_lengths(&ids);
        }
        let told = Moves::told(args);
        if let Some(end) = told {
            end.check(&self.history.state().model, &ids)?;
        } else if !args.given("to") {
            return Err(bad(
                "end",
                "say which end changes: `start` or `end`, or a point `near` it",
                "Welches Ende ändert sich? „Anfang“ oder „Ende“ sagen oder das Holz nahe daran anklicken",
            ));
        }
        let goal = match (args.number("by"), args.vector("to"), args.number("length")) {
            (Some(by), None, None) => Change::By(by),
            (None, Some(to), None) => Change::UpTo(to, args.in_plan("to")),
            (None, None, Some(length)) => Change::To(length),
            (None, None, None) => {
                return Err(bad(
                    "by",
                    "give the change, a point `to` which the end goes, or the new `length`",
                    "Es fehlt die Änderung, ein Punkt, bis zu dem das Ende geht („bis“), oder die neue Länge („länge“)",
                ));
            }
            (by, to, _) => {
                let second = if by.is_some() && to.is_some() {
                    "to"
                } else {
                    "length"
                };
                return Err(bad(
                    second,
                    "give only one of the change `by`, the point `to` and the new `length`",
                    "Nur eines davon: die Änderung, der Punkt, bis zu dem es geht, oder die neue Länge",
                ));
            }
        };
        let model = &self.history.state().model;
        let geometry = self
            .with_engine(|engine| Arc::clone(engine.geometry()))
            .ok_or_else(busy)?;
        // How much longer each beam gets. What is none or is not there is refused below.
        let mut longer: Vec<(ElementId, f64, bool)> = Vec::new();
        let mut targets = LengthTargets::default();
        for id in ids.iter().copied() {
            let beam = model.element(id).is_some_and(Element::has_free_length);
            let (by, at_start) = if beam {
                targets.travel(geometry.as_ref(), model, id, told, goal)?
            } else if let Change::By(by) = goal {
                (by, false)
            } else {
                (f64::INFINITY, false)
            };
            longer.push((id, by, at_start));
        }
        if longer.iter().all(|(_, by, _)| by.abs() <= LEAST_CHANGE) {
            // Nothing to do: no undo step, and the caller is told.
            let mut outcome = Outcome::default();
            outcome.notes.push(Message::new(
                "Nothing changed: the length change is 0.",
                "Nichts geändert: Die Längenänderung ist 0.",
            ));
            return Ok(outcome);
        }
        self.edit(
            Message::new("Change length", "Länge ändern"),
            None,
            move |doc, outcome| {
                let before = doc.model.clone();
                for (id, by, at_start) in longer.iter().copied() {
                    let element = doc
                        .model
                        .element(id)
                        .cloned()
                        .ok_or_else(|| model_error(ModelError::UnknownElement(id)))?;
                    need_beam(id, &element)?;
                    if by.abs() > LEAST_CHANGE {
                        lengthen(&mut doc.model, id, by, at_start)?;
                    }
                }
                doc.model.hold_wood(&before).map_err(model_error)?;
                let ends = longer
                    .iter()
                    .map(|(id, _, at_start)| (*id, if *at_start { End::Start } else { End::End }));
                let ends: Vec<(ElementId, End)> = ends.collect();
                let mut fits = (Fit::of(&before), Fit::of_doc(doc));
                targets.check(geometry.as_ref(), &doc.model, &mut fits)?;
                let models = (&before, &doc.model);
                say_lengths(models, &fits, &ends, &mut outcome.notes);
                Ok(())
            },
        )
    }

    // ---- joints ----

    /// Adds the joint that `make` finds for the model as it is.
    pub(crate) fn add_joint(
        &mut self,
        name: Message,
        make: impl FnOnce(&frato_timber::Model) -> Result<JointParams, CommandError>,
    ) -> Result<Outcome, CommandError> {
        self.add_tied(name, Ties::default(), make)
    }

    fn add_tied(
        &mut self,
        name: Message,
        ties: Ties,
        make: impl FnOnce(&frato_timber::Model) -> Result<JointParams, CommandError>,
    ) -> Result<Outcome, CommandError> {
        self.edit(name, None, move |doc, outcome| {
            let params = make(&doc.model)?;
            if let Some(id) = already_there(&doc.model, &params) {
                return Err(same_there(id));
            }
            let gone = clear_ridge(&mut doc.model, &params, &mut outcome.notes)?;
            let id = doc.model.add_joint(params).map_err(model_error)?;
            for old in gone {
                doc.receipts.replace(old, id);
            }
            doc.model.bind(id, None, None);
            crate::constructions::tie(doc, std::iter::once(id), None);
            ties.set(doc, id, None)?;
            outcome.value = json!({ "joint": id.0 });
            Fit::say_made(&doc.model, &[id], &mut outcome.notes);
            joints::say_behind(&doc.model, &[id], &mut outcome.notes);
            Ok(())
        })
    }

    fn joint_plane_cut(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let point = need(args.vector("point"), "point")?;
        let normal = need(args.vector("normal"), "normal")?;
        let keep = need(args.vector("keep"), "keep")?;
        let geometry = self.with_engine(|engine| Arc::clone(engine.geometry()));
        self.edit(
            Message::new("Cut off", "Kappen"),
            None,
            move |doc, outcome| {
                let mut made = Vec::new();
                for id in ids.iter().copied() {
                    let frame = doc
                        .model
                        .element(id)
                        .map(|e| e.frame)
                        .ok_or_else(|| model_error(ModelError::UnknownElement(id)))?;
                    let params = verified(
                        &doc.model,
                        JointParams::PlaneCut(PlaneCut {
                            element: id,
                            point: frame.point_to_local(point),
                            normal: frame.vector_to_local(normal),
                            keep: frame.point_to_local(keep),
                        }),
                    )?;
                    let id = doc.model.add_joint(params).map_err(model_error)?;
                    doc.model.bind(id, None, None);
                    made.push(id.0);
                }
                outcome.value = json!({ "joints": made });
                let note =
                    geometry.and_then(|own| trimming::say_cut_off(own.as_ref(), &doc.model, &ids));
                outcome.notes.extend(note);
                Ok(())
            },
        )
    }

    fn joint_notch(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let hosts = need(args.elements("hosts"), "hosts")?.to_vec();
        let guests = need(args.elements("guests"), "guests")?.to_vec();
        let clearance = need(args.number("clearance"), "clearance")?;
        self.add_joint(Message::new("Notch", "Ausklinken"), move |model| {
            verified(
                model,
                JointParams::Notch(Notch {
                    hosts,
                    guests,
                    clearance,
                }),
            )
        })
    }

    fn joint_end_cut(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let params = joints::end_cut(args)?;
        self.add_joint(Message::new("Cut end", "Ende schneiden"), move |model| {
            verified(model, params)
        })
    }

    fn joint_trim(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = Message::new("Trim to", "Anpassen");
        let clicked = args.vector("near");
        match target(args, "guest", "host")? {
            Target::Pair(guest, host) => self.trim_pair(name, guest, host, clicked),
            Target::Many(ids) => match self.pair_that_crosses(&ids)? {
                Some((guest, host)) => self.trim_pair(name, guest, host, clicked),
                None => self.joints_by_contact(name, Method::Trim, ids),
            },
        }
    }

    fn joint_tenon(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let usual = self.usual::<crate::UsualTenons>();
        let length = usual.length;
        let not_taken = usual.not_on_a_slope(Text::new("length", "zapfenlänge"));
        let not_taken = not_taken.filter(|_| args.number("length").is_none());
        let is_given = args.given("tenon_direction");
        let direction = args.choice("tenon_direction").filter(|_| is_given);
        let direction = direction.map(tenon_direction);
        let options = TenonOptions {
            thickness: args.given_number("thickness").unwrap_or(usual.thickness),
            width: args.number("width"),
            length: args.number("length"),
            play: args.given_number("play").unwrap_or(usual.play),
            direction,
            shape: joints::tenon_shape(args, TenonShape::Square)?,
            offset: ["offset_y", "offset_z"].map(|name| args.number(name).unwrap_or(0.0)),
        };
        let stands_square =
            direction == Some(TenonDirection::Flat) && options.shape != TenonShape::Square;
        let name = Message::new("Mortise and tenon", "Zapfen anlegen");
        let target = target(args, "guest", "host")?;
        if args.choice("existing") == Some("change") {
            let ids = match target {
                Target::Pair(guest, host) => vec![guest, host],
                Target::Many(ids) => ids,
            };
            return self.change_tenons(&ids, &args.patch(&OF_TENON));
        }
        match target {
            Target::Pair(guest, host) => self.add_joint(name, move |model| {
                suggest::tenon_with_usual(model, guest, host, options, length).map_err(|why| {
                    let is_far = |why: &IssueKind| {
                        matches!(
                            why,
                            IssueKind::DoNotMeet
                                | IssueKind::EndsBefore { .. }
                                | IssueKind::GoesPast { .. }
                        )
                    };
                    let turned = is_far(&why)
                        .then(|| {
                            suggest::tenon_with_usual(model, host, guest, options, length).ok()
                        })
                        .flatten();
                    match turned {
                        Some(turned) => {
                            let there = already_there(model, &turned);
                            let told = wrong_way_round(model, guest, host, there, args);
                            CommandError::Refused(told)
                        }
                        None => apart(model, guest, host, &why),
                    }
                })
            }),
            Target::Many(ids) => self.joints_by_contact(name, Method::Tenon(options, length), ids),
        }
        .map(|mut outcome| {
            outcome
                .notes
                .extend(stands_square.then(joints::round_is_square));
            if let Some(note) = not_taken {
                let made = outcome.value.get("joints").and_then(Value::as_array);
                let made = made.into_iter().flatten().chain(outcome.value.get("joint"));
                let model = &self.history.state().model;
                let mut made = made.filter_map(|id| Some(&model.joint(JointId(id.as_u64()?))?.params));
                let is_slanting = |params: &JointParams| matches!(params, JointParams::Tenon(tenon) if suggest::is_as_deep_as_usual(model, tenon));
                if made.any(is_slanting) {
                    outcome.notes.push(note);
                }
            }
            outcome
        })
    }

    fn joint_step(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let options = StepOptions {
            kind: joints::step_kind(need(args.choice("kind"), "kind")?),
            depth: args.number("depth"),
            heel_depth: args.number("heel_depth"),
            gap: need(args.number("gap"), "gap")?,
            full_width: need(args.flag("full_width"), "full_width")?,
        };
        let name = Message::new("Step joint", "Versatz anlegen");
        match target(args, "guest", "host")? {
            Target::Pair(guest, host) => self.add_joint(name, move |model| {
                suggest::step(model, guest, host, options)
                    .map_err(|why| apart(model, guest, host, &why))
            }),
            Target::Many(ids) => self.joints_by_contact(name, Method::Step(options), ids),
        }
    }

    fn joint_dovetail(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let options = DovetailOptions {
            length: need(args.number("length"), "length")?,
            width: args.number("width"),
            height: args.number("height"),
            flank: need(args.number("flank"), "flank")?,
            clearance: need(args.number("clearance"), "clearance")?,
            entry: args.choice("entry").map(recesses::face_of),
        };
        let name = Message::new("Dovetail", "Schwalbenschwanz anlegen");
        match target(args, "guest", "host")? {
            Target::Pair(guest, host) => self.add_joint(name, move |model| {
                suggest::dovetail(model, guest, host, options)
                    .map_err(|why| apart(model, guest, host, &why))
            }),
            Target::Many(ids) => self.joints_by_contact(name, Method::Dovetail(options), ids),
        }
    }

    fn joint_splice(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let options = SpliceOptions {
            kind: joints::splice_kind(need(args.choice("kind"), "kind")?),
            length: args.number("length"),
            clearance: need(args.number("clearance"), "clearance")?,
            step: args.number("step"),
            face_clearance: need(args.number("face_clearance"), "face_clearance")?,
            wedge: need(args.number("wedge"), "wedge")?,
        };
        joints::check_splice(options)?;
        let name = Message::new("Splice", "Stoß anlegen");
        match target(args, "first", "second")? {
            Target::Pair(first, second) => self.add_joint(name, move |model| {
                suggest::splice(model, first, second, options)
                    .map_err(|why| apart(model, first, second, &why))
            }),
            Target::Many(ids) => self.joints_by_contact(name, Method::Splice(options), ids),
        }
    }

    fn joint_bridle(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let options = BridleOptions {
            thickness: args.number("thickness"),
            clearance: need(args.number("clearance"), "clearance")?,
        };
        let name = Message::new("Bridle joint", "Scherzapfen anlegen");
        match target(args, "first", "second")? {
            Target::Pair(first, second) => self.add_joint(name, move |model| {
                suggest::bridle(model, first, second, options)
                    .map_err(|why| apart(model, first, second, &why))
            }),
            Target::Many(ids) => self.joints_by_contact(name, Method::Bridle(options), ids),
        }
    }

    fn joint_half_lap(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let options = LapOptions {
            ratio: need(args.number("ratio"), "ratio")?,
            clearance: need(args.number("clearance"), "clearance")?,
            side_clearance: args.number("side_clearance"),
            back_cut: args.number("back_cut"),
        };
        let name = Message::new("Half lap", "Überblatten");
        match target(args, "first", "second")? {
            Target::Pair(first, second) => self.add_joint(name, move |model| {
                suggest::half_lap(model, first, second, options)
                    .map_err(|why| apart(model, first, second, &why))
            }),
            Target::Many(ids) => self.joints_by_contact(name, Method::HalfLap(options), ids),
        }
    }

    fn joint_birdsmouth(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let depth = args.number("depth");
        let name = Message::new("Birdsmouth", "Kerve anlegen");
        match target(args, "rafter", "purlin")? {
            Target::Pair(rafter, purlin) => {
                // With others coupled to it the line would move those too, the purlin among them.
                let is_alone = self.expand_joined(&BTreeSet::from([rafter])).len() == 1;
                self.add_joint(name, move |model| {
                    suggest::birdsmouth(model, rafter, purlin, depth)
                        .map_err(|why| if is_alone { why } else { not_to_move(why) })
                        .map_err(|why| apart(model, rafter, purlin, &why))
                })
            }
            Target::Many(ids) => self.joints_by_contact(name, Method::Birdsmouth(depth), ids),
        }
    }

    fn joint_ridge(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let gap = need(args.number("gap"), "gap")?;
        let name = Message::new("Ridge", "First anlegen");
        match target(args, "first", "second")? {
            Target::Pair(first, second) => self.add_joint(name, move |model| {
                suggest::ridge(model, first, second, gap)
                    .map_err(|why| apart(model, first, second, &why))
            }),
            Target::Many(ids) => self.joints_by_contact(name, Method::Ridge(gap), ids),
        }
    }

    fn joint_drill(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let start = need(args.vector("start"), "start")?;
        let direction = need(args.vector("direction"), "direction")?;
        let diameter = need(args.number("diameter"), "diameter")?;
        let depth = args.number("depth");
        let ties = Ties::of(args);
        self.add_tied(Message::new("Bore", "Bohren"), ties, move |model| {
            suggest::drilling(model, &ids, start, direction, diameter, depth)
                .map_err(|why| CommandError::Refused(said(model, &why)))
        })
    }

    fn joint_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let model = &self.history.state().model;
        if args.given("joint") && args.given("joints") {
            return Err(bad(
                "joints",
                "Give either joint or joints, not both.",
                "Entweder Verbindung oder Verbindungen angeben, nicht beides.",
            ));
        }
        let (ids, _) = joints::to_release(model, &self.selection, args)?;
        let id = need(ids.first().copied(), "joint")?;
        let kind = |id| {
            let joint = model.joint(id)?;
            let hardware = match &joint.params {
                JointParams::Fastener(row) => Some(row.parts.kind),
                _ => None,
            };
            Some((joints::describe(model, &joint.params).command, hardware))
        };
        let first = kind(id);
        if let Some(other) = ids.iter().find(|other| kind(**other) != first) {
            return Err(bad(
                "joints",
                format!("Joint {other} is not of the same kind as {id}"),
                format!("Verbindung {other} ist nicht von derselben Art wie {id}"),
            ));
        }
        let enabled = args.flag("enabled");
        let add = args.elements("add").map(<[ElementId]>::to_vec);
        let patch = match args.object("params") {
            Some(patch) => patch.clone(),
            None if enabled.is_some() || add.is_some() => serde_json::Map::new(),
            None => {
                return Err(bad(
                    "params",
                    "give values to change, or enabled, or add",
                    "Es fehlen Werte zum Ändern, oder aktiv, oder dazu",
                ));
            }
        };
        let patch_args = {
            let model = &self.history.state().model;
            let old = model
                .joint(id)
                .ok_or_else(|| model_error(ModelError::UnknownJoint(id)))?;
            if matches!(old.params, JointParams::PlaneCut(_))
                && let Some(key) = ["tilt", "turn"]
                    .into_iter()
                    .find(|key| patch.contains_key(*key))
            {
                return Err(bad(
                    &format!("params.{key}"),
                    "This cut is a plane cut, not an end cut, so it cannot be changed by angles. Change point, normal and keep, or release it and make a new end cut.",
                    "Dieser Schnitt ist ein Kappschnitt, kein Stirnschnitt, und lässt sich nicht über Winkel ändern. Ändere Punkt, Normale und Behalten, oder löse ihn und setze einen neuen Stirnschnitt.",
                ));
            }
            let command = joints::describe(model, &old.params).command;
            let (_, spec) = modules::find(command)?;
            parse(spec, &Value::Object(patch), &self.lookup(), true, false)
                .map_err(inside_params)?
        };
        // Switching and taking a preset are steps of their own; typing in one field is one step in
        // all.
        let key =
            (ids.len() == 1 && enabled.is_none() && add.is_none() && !patch_args.given(PRESET))
                .then(|| format!("joint:{}:{}", id.0, patch_args.names().join(",")));
        let name = match (enabled, patch_args.names().is_empty()) {
            (Some(true), true) => Message::new("Activate joint", "Verbindung aktivieren"),
            (Some(false), true) => Message::new("Suspend joint", "Verbindung aussetzen"),
            _ => Message::new("Change joint", "Verbindung ändern"),
        };
        let selection = self.selection.clone();
        self.edit(name, key, move |doc, outcome| {
            let before = doc.model.clone();
            let mut change = |id: JointId| -> Result<(), CommandError> {
                let joint = doc
                    .model
                    .joint(id)
                    .ok_or_else(|| model_error(ModelError::UnknownJoint(id)))?;
                let old = joint.params.clone();
                // Timbers that were split at the joint are whole for it.
                let united = doc.model.united(joint);
                let mut new = joints::edit(&united, id, &old, &patch_args, &selection)?;
                if let Some(add) = &add {
                    new = take_in(&united, new, add)?;
                }
                let other_end = joints::other_end(&united, &old, &new);
                let is_other = new != old;
                let named = recesses::named_anew(&united, &old, &patch_args);
                if [
                    "start",
                    "end",
                    "direction",
                    "count",
                    "rows",
                    "kind",
                    "only_selected",
                ]
                .iter()
                .any(|key| patch_args.given(key))
                    || add.is_some()
                {
                    doc.centred_bolts.remove(&id);
                }
                let changes = joint.remeasure(&united, &mut new);
                // Changing a distance from an existing stop does not name a different stop.
                let measured = matches!(joint.bound, Some(frato_timber::Binding::Single { .. }))
                    && match (&old, &new) {
                        // One that runs through now has two references, as if it were new.
                        (JointParams::Recess(a), JointParams::Recess(b)) => {
                            let wood = united.element(b.element);
                            a.element == b.element
                                && !wood.is_some_and(|wood| frato_timber::line::through(b, wood))
                        }
                        (JointParams::Drilling(a), JointParams::Drilling(b)) => {
                            a.elements == b.elements
                        }
                        (JointParams::Fastener(a), JointParams::Fastener(b)) => {
                            a.elements == b.elements && a.parts.kind == b.parts.kind
                        }
                        _ => false,
                    }
                    && named.is_none()
                    && !patch_args.given("points")
                    && !patch_args.given("planes")
                    && frato_timber::line::reference(&new, &united).is_none();
                let recount = is_other && !measured && (changes.contains(&true) || named.is_some());
                let keep = joint.tied() && !recount;
                doc.model.replace_joint(id, new).map_err(model_error)?;
                if !keep {
                    doc.model.bind(id, Some(&before), named);
                }
                if recount {
                    use frato_timber::Binding::Edge;
                    crate::constructions::tie(doc, std::iter::once(id), named);
                    let was = before.joint(id).and_then(|j| j.bound.clone());
                    let now = doc.model.joint(id).and_then(|j| j.bound.clone());
                    if let (Some(Edge { to, far }), Some(Edge { to: x, far: y })) = (was, now) {
                        let [left, right] = changes;
                        let to = if left { x } else { to };
                        let far = if right { y } else { far };
                        doc.model.set_bound(id, Some(Edge { to, far }));
                    }
                }
                // Said alone, a value chooses the end that is there now. Beside others it can be the one that was shown.
                let was = (!Ties::alone(&patch_args))
                    .then(|| before.joint(id))
                    .flatten();
                Ties::of(&patch_args)
                    .set(doc, id, was)
                    .map_err(inside_params)?;
                if let (JointParams::Tenon(was), Some(JointParams::Tenon(is))) =
                    (&old, doc.model.joint(id).map(|joint| &joint.params))
                    && is.direction == TenonDirection::Flat
                    && is.radius() > 0.0
                    && (patch_args.given("tenon_direction") || was.radius() == 0.0)
                {
                    outcome.notes.push(joints::round_is_square());
                }
                if let Some((other, turned, note)) = other_end {
                    if let Some(params) = turned {
                        doc.model
                            .replace_joint(other, params)
                            .map_err(model_error)?;
                    }
                    outcome.notes.push(note);
                }
                if let Some(enabled) = enabled {
                    doc.model
                        .set_joint_enabled(id, enabled)
                        .map_err(model_error)?;
                }
                if doc.model.joint(id) != before.joint(id) {
                    doc.element_screws.changed_by_hand(id);
                }
                // An edit that leaves the joint without effect is allowed, so that typing can pass
                // through such values; the user is told.
                // What is new at a bore is told after every command, see `Fit::say_bores`.
                let told_later = doc.model.new_bore_issues(&before);
                let is_own = |issue: &&JointIssue| issue.joint == id && !told_later.contains(issue);
                let elements = doc.model.joint(id).map(Joint::elements);
                let mut issues = Vec::new();
                for element in elements.unwrap_or_default() {
                    let part = doc.model.part(element).map_err(model_error)?;
                    for issue in part.issues.iter().filter(is_own) {
                        issues.push(issue.kind.clone());
                        let mut note = said(&doc.model, &issue.kind);
                        if ids.len() > 1 {
                            note.en = format!("Joint {id}: {}", note.en);
                            note.de = format!("Verbindung {id}: {}", note.de);
                        }
                        if !outcome.notes.contains(&note) {
                            outcome.notes.push(note);
                        }
                    }
                }
                if is_other {
                    let own = BTreeSet::from([id]);
                    let crowded = doc.model.crowded_tenons(&own);
                    let near = crowded.get(&id).copied();
                    let note = near.and_then(|near| joints::little_between(&doc.model, id, near));
                    outcome.notes.extend(note);
                }
                if patch_args.choice("kind") == Some("dowel")
                    && let Some(group) = doc.model.fastener_group(id)
                {
                    outcome
                        .notes
                        .extend(crate::fasteners::as_peg(&group.shafts));
                }
                let slipped = say_slipped(&before, &doc.model, id, &issues);
                outcome.notes.extend(slipped);
                if patch_args.given("length") {
                    joints::say_behind(&doc.model, &[id], &mut outcome.notes);
                }
                Ok(())
            };
            for &id in &ids {
                if let Err(error) = change(id) {
                    if ids.len() == 1 {
                        return Err(error);
                    }
                    let message = match error {
                        CommandError::BadParameter { message, .. }
                        | CommandError::Refused(message)
                        | CommandError::NotAvailable(message) => message,
                        other => return Err(other),
                    };
                    return Err(CommandError::Refused(Message::new(
                        format!("Joint {id}: {}", message.en),
                        format!("Verbindung {id}: {}", message.de),
                    )));
                }
            }
            Ok(())
        })
    }

    fn joint_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let (ids, is_several) =
            joints::to_release(&self.history.state().model, &self.selection, args)?;
        self.edit(
            Message::new("Release joint", "Verbindung lösen"),
            None,
            move |doc, outcome| {
                for id in &ids {
                    doc.model.remove_joint(*id).map_err(model_error)?;
                    doc.receipts.retire(*id);
                    doc.element_screws.deleted_by_hand(*id);
                }
                doc.constructions.restore_shoulders(&mut doc.model)?;
                if is_several {
                    outcome.notes.push(joints::released(&ids));
                }
                Ok(())
            },
        )
    }
}

/// The joint, if added to the model it gives no issue. Joints the model takes without looking are
/// checked this way before they are made.
pub(crate) fn verified(
    model: &frato_timber::Model,
    params: JointParams,
) -> Result<JointParams, CommandError> {
    let mut trial = model.clone();
    let id = trial.add_joint(params.clone()).map_err(model_error)?;
    for element in params.elements() {
        let part = trial.part(element).map_err(model_error)?;
        if let Some(issue) = part.issues.iter().find(|issue| issue.joint == id) {
            return Err(suggestion(issue.kind.clone()));
        }
    }
    if let Some(why) = trial.cuts_nothing(id) {
        let told = match &params {
            JointParams::Notch(p) if p.hosts.len() == 1 && p.guests.len() == 1 => {
                told(model, &params.elements(), &why)
            }
            _ => Message::from(&why),
        };
        return Err(CommandError::Refused(told));
    }
    Ok(params)
}

pub(crate) fn not_built(model: &frato_timber::Model, id: ElementId) -> CommandError {
    let name = model.called(id);
    refused(
        format!("Element {name} could not be built, so there is nothing to export."),
        format!("Das Holz {name} ließ sich nicht herstellen, darum gibt es nichts auszugeben."),
    )
}

pub(crate) fn busy() -> CommandError {
    refused(
        "The geometry is busy; try again.",
        "Die Geometrie ist beschäftigt; bitte noch einmal versuchen.",
    )
}

pub(crate) fn list_error(error: frato_lists::ListError) -> CommandError {
    refused(
        format!("The list could not be made: {error}"),
        format!("Die Liste ließ sich nicht erstellen: {}", error.german()),
    )
}

pub(crate) fn write_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), CommandError> {
    write_files(&[(path, bytes)], |_| Ok(()), |bytes| *bytes)
}

/// A file command supplies its complete set of names and a byte source for each one.
/// The cheap checks precede even format-specific reads. Infallible renderers can produce
/// one page at a time instead of keeping a second copy of every sheet in memory.
pub(crate) fn write_files<'a, P: AsRef<std::path::Path>, T, B: AsRef<[u8]>>(
    files: &'a [(P, T)],
    check: impl Fn(&std::path::Path) -> Result<(), CommandError>,
    bytes: impl Fn(&'a T) -> B,
) -> Result<(), CommandError> {
    let failed = |error: frato_io_native::Error| CommandError::Refused(error.message().clone());
    let names = files.iter().map(|(name, _)| name.as_ref());
    let outputs = frato_io_native::Output::plan(names).map_err(failed)?;
    for output in &outputs {
        crate::exports::check_output(output.path())?;
        check(output.path())?;
    }
    for (index, (output, (_, source))) in outputs.into_iter().zip(files).enumerate() {
        let contents = bytes(source);
        let placed = output.path().to_owned();
        if let Err(error) = output.write(contents.as_ref()) {
            if files.len() == 1 {
                return Err(failed(error));
            }
            // All siblings share the folder named in the error. The failing file and
            // the rest of the set have not been placed.
            let names = |rows: &[(P, T)]| {
                rows.iter()
                    .filter_map(|(path, _)| path.as_ref().file_name())
                    .map(|name| name.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let (done, left) = files.split_at(index);
            let left = names(left);
            let why = error.message();
            if done.is_empty() {
                return Err(refused(
                    format!("{} Not written: {left}.", why.en),
                    format!("{} Nicht geschrieben: {left}.", why.de),
                ));
            }
            let done = names(done);
            return Err(refused(
                format!("{} Written: {done}. Not written: {left}.", why.en),
                format!("{} Geschrieben: {done}. Nicht geschrieben: {left}.", why.de),
            ));
        }
        crate::exports::placed(&placed, contents.as_ref());
    }
    Ok(())
}

/// Lets the fasteners between moved and other elements go to where these are joined now, and says which
/// joints no longer fit and which timbers are of another length now.
pub(crate) fn settle_moved(
    doc: &mut Doc,
    before: &Model,
    ids: &[ElementId],
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let moved: BTreeSet<ElementId> = ids.iter().copied().collect();
    let reaches_out = |joint: &Joint| {
        let elements = joint.elements();
        let inside = elements.iter().filter(|id| moved.contains(id)).count();
        inside > 0 && inside < elements.len()
    };
    if !before.joints().any(reaches_out) {
        return Ok(());
    }
    doc.model.settle(before).map_err(model_error)?;
    let (was, is) = (Fit::of(before), Fit::of_doc(doc));
    is.say_issues(&was, &doc.model, notes);
    is.say_measures(&was, &doc.model, &BTreeSet::new(), notes);
    Ok(())
}

/// Says which joints lost a piece of a timber and no longer fit at those that are left, and what that does to the
/// length of their timbers.
fn say_smaller(
    before: &Model,
    after: &Model,
    by_rule: &BTreeSet<JointId>,
    notes: &mut Vec<Message>,
) {
    let lost = |joint: &&Joint| {
        let old = before.joint(joint.id).map(Joint::elements);
        old.is_some_and(|old| old.len() > joint.elements().len())
    };
    let named: BTreeSet<ElementId> = after
        .joints()
        .filter(lost)
        .flat_map(Joint::elements)
        .collect();
    if named.is_empty() {
        return;
    }
    let (was, is) = (Fit::of(before), Fit::of(after).without(by_rule));
    is.say_issues(&was, after, notes);
    let others = after.elements().map(|(id, _)| id);
    let others = others.filter(|id| !named.contains(id)).collect();
    is.say_measures(&was, after, &others, notes);
}

/// Says of timbers that were made longer or shorter which of them are sawn as before, as a joint says where they
/// end, which joints no longer fit, and which others got another length with them.
pub(crate) fn say_lengths(
    (before, after): (&Model, &Model),
    (was, is): &(Fit, Fit),
    changed: &[(ElementId, End)],
    notes: &mut Vec<Message>,
) {
    say_held((before, was), (after, is), changed, notes);
    is.say_issues(was, after, notes);
    let own: BTreeSet<ElementId> = changed.iter().map(|(id, _)| *id).collect();
    is.say_measures(was, after, &own, notes);
}

/// From where to where a finished beam goes.
pub(crate) fn finished(
    geometry: &dyn Geometry,
    model: &Model,
    id: ElementId,
) -> Result<(f64, f64), CommandError> {
    finished_span(geometry, model, id).ok_or_else(|| {
        let name = model.called(id);
        refused(
            format!("Nobody can tell how long {name} is when it is finished: its shape could not be worked out. Nothing was changed. The check names what is wrong with it."),
            format!("Wie lang {name} fertig ist, lässt sich nicht sagen: Seine Form konnte nicht berechnet werden. Nichts wurde geändert. Die Prüfung nennt, was daran nicht stimmt."),
        )
    })
}

/// Says that a joint decides where this end of a timber is.
pub(crate) fn held_by(name: &str, joint: JointId) -> CommandError {
    refused(
        format!(
            "At this end joint {joint} says where {name} stops, however long it is drawn. Nothing was changed. Choose the other end, move the other timber or change the joint."
        ),
        format!(
            "An diesem Ende bestimmt Verbindung {joint}, wo {name} aufhört, egal wie lang es gezeichnet ist. Nichts wurde geändert. Wähle das andere Ende, verschiebe das andere Holz oder ändere die Verbindung."
        ),
    )
}

/// Refuses a length that the finished timber did not get, or that cost it the joint at this end, and says why.
pub(crate) fn check_sawn(
    geometry: &dyn Geometry,
    model: &Model,
    fits: &(Fit, Fit),
    end: (ElementId, End),
    wanted: f64,
) -> Result<(), CommandError> {
    check_target(geometry, model, fits, end, LengthTarget::Sawn(wanted)).map(|_| ())
}

/// Check only after all the joints have followed; report the very length we measured.
pub(crate) fn check_target(
    geometry: &dyn Geometry,
    model: &Model,
    (was, is): &(Fit, Fit),
    (id, end): (ElementId, End),
    target: LengthTarget,
) -> Result<f64, CommandError> {
    let name = model.called(id);
    let held = |joint: JointId| held_by(&name, joint);
    let own = |joint: &&Joint| joint.enabled && joint.elements().contains(&id);
    let at_end = |end| {
        model
            .joints()
            .filter(own)
            .filter(move |joint| joints::ends_at(&joint.params, id, end))
    };
    if matches!(target, LengthTarget::Sawn(_))
        && let Some(lost) = at_end(end).find(|joint| is.is_lost(was, joint.id))
    {
        return Err(held(lost.id));
    }
    let (from, to) = finished(geometry, model, id)?;
    let length = to - from;
    let end = match target {
        LengthTarget::Sawn(wanted) => {
            if (length - wanted).abs() < OFF {
                return Ok(length);
            }
            end
        }
        LengthTarget::Ends([start, far]) => {
            let own = model
                .element(id)
                .ok_or_else(|| model_error(ModelError::UnknownElement(id)))?;
            let at = |x: f64| own.frame.origin() + x * own.frame.x();
            let start_ok = at(from).distance(start) <= REACHED;
            let far_ok = at(to).distance(far) <= REACHED;
            match (start_ok, far_ok) {
                (true, true) => return Ok(length),
                (false, true) => End::Start,
                (true, false) => End::End,
                (false, false) => end,
            }
        }
    };
    // A named end joint can hold the wood even if the new blank happens to end right there.
    if let Some(joint) = at_end(end).find(|joint| is.holds(joint.id)) {
        return Err(held(joint.id));
    }
    // A cut can hold the end too: without it the end would be somewhere else.
    let place = |(from, to): (f64, f64)| if end == End::Start { from } else { to };
    for joint in model.joints().filter(own) {
        let mut without = model.clone();
        without.remove_joint(joint.id).map_err(model_error)?;
        let free = finished_span(geometry, &without, id);
        if free.is_some_and(|free| (place(free) - place((from, to))).abs() > REACHED) {
            return Err(held(joint.id));
        }
    }
    let LengthTarget::Sawn(wanted) = target else {
        return Err(refused(
            format!(
                "{name} cannot reach the point with its cuts and joints while the opposite end stays put. Nothing was changed."
            ),
            format!(
                "{name} kann mit seinen Schnitten und Verbindungen den Punkt nicht erreichen, wenn das andere Ende stehen bleibt. Nichts wurde geändert."
            ),
        ));
    };
    let [en, de] = [Language::English, Language::German]
        .map(|language| [to - from, wanted].map(|length| number(length, 1, language)));
    Err(refused(
        format!(
            "{name} would be {} long and not {}, as its other end changes too. Nothing was changed. Take it by itself.",
            en[0], en[1]
        ),
        format!(
            "{name} würde {} lang und nicht {}, weil sich auch sein anderes Ende ändert. Nichts wurde geändert. Nimm es für sich allein.",
            de[0], de[1]
        ),
    ))
}

/// Says of timbers that are drawn longer or shorter at an end which of them are sawn as before, and why.
pub(crate) fn say_held(
    (before, was): (&Model, &Fit),
    (after, is): (&Model, &Fit),
    changed: &[(ElementId, End)],
    notes: &mut Vec<Message>,
) {
    let drawn = |id: ElementId| {
        let element = after.element(id).filter(|own| own.has_free_length());
        element.map(Element::length)
    };
    for (id, end) in changed {
        let is_changed = before.element(*id) != after.element(*id);
        let (Some(drawn), Some(sawn)) = (drawn(*id), is.length(*id)) else {
            continue;
        };
        if !is_changed || is.other_length(was, *id).is_some() {
            continue;
        }
        let holds = |joint: &&Joint| joint.enabled && joints::ends_at(&joint.params, *id, *end);
        let Some(joint) = after.joints().find(holds).map(|joint| joint.id) else {
            continue;
        };
        let name = after.called(*id);
        let [en, de] = [Language::English, Language::German]
            .map(|language| [drawn, sawn].map(|length| number(length, 1, language)));
        notes.push(Message::new(
            format!(
                "{name} is drawn {} long now and is still sawn to {}: at this end joint {joint} says where it stops. To change that, move the other timber or change the joint",
                en[0], en[1]
            ),
            format!(
                "{name} ist jetzt {} lang gezeichnet, gesägt wird es weiter auf {}: An diesem Ende bestimmt Verbindung {joint}, wo es aufhört. Zum Ändern das andere Holz schieben oder die Verbindung ändern",
                de[0], de[1]
            ),
        ));
    }
}

/// Refuses what has no length to change.
pub(crate) fn need_beam(id: ElementId, element: &Element) -> Result<(), CommandError> {
    let name = id.with_name(&element.attributes.name);
    match element.kind {
        _ if element.has_free_length() => Ok(()),
        Kind::Beam { .. } => Ok(()),
        Kind::Panel { .. } => Err(refused(
            format!("{name} is a panel and has no length to change."),
            format!("{name} ist eine Platte und hat keine Länge zum Ändern."),
        )),
        Kind::Body(_) => Err(refused(
            format!(
                "The shape of {name} was made in another program; it cannot be made longer or shorter. Cut it off with a cut."
            ),
            format!(
                "Die Form von {name} stammt aus einem anderen Programm; die Länge lässt sich nicht ändern. Kürzen geht mit einem Schnitt."
            ),
        )),
    }
}

/// Makes a timber longer at one end, or shorter. Its fasteners and cuts stay where they belong. Its bores are left to
/// [`Model::hold_wood`], once for all timbers.
pub(crate) fn lengthen(
    model: &mut Model,
    id: ElementId,
    by: f64,
    at_start: bool,
) -> Result<(), CommandError> {
    let before = other_length(model, id, by, at_start)?;
    model.hold_cuts(id, &before).map_err(model_error)
}

/// The same, but its cuts stay where they are in the world and do not go along with the end that moves.
pub(crate) fn lengthen_under_cuts(
    model: &mut Model,
    id: ElementId,
    by: f64,
    at_start: bool,
) -> Result<(), CommandError> {
    let before = other_length(model, id, by, at_start)?;
    model.leave_cuts(id, &before).map_err(model_error)
}

/// Gives a timber another length, with its fasteners where they were. The answer is the timber as it was.
fn other_length(
    model: &mut Model,
    id: ElementId,
    by: f64,
    at_start: bool,
) -> Result<Element, CommandError> {
    let before = model.element(id).cloned();
    let before = before.ok_or_else(|| model_error(ModelError::UnknownElement(id)))?;
    let mut next = before.clone();
    let length = next.length() + by;
    next.set_length(length).map_err(model_error)?;
    if at_start {
        let moved = next.frame.moved(-next.frame.x() * by);
        next.frame = moved.map_err(geometry_error)?;
    }
    model.replace_element(id, next).map_err(model_error)?;
    model.hold_fasteners(id, &before.frame);
    Ok(before)
}

/// Names the bores that came out at the far side and do not any more.
fn blind_now(before: &Model, model: &Model) -> Option<Message> {
    let blind = model.no_longer_through(before);
    let words = blind.iter().filter_map(|id| {
        let JointParams::Drilling(bore) = &model.joint(*id)?.params else {
            return None;
        };
        let timbers = names(model, &bore.elements);
        let say = |language| {
            let deep = number(bore.depth.unwrap_or_default(), 1, language);
            format!("{id} ({timbers}, {deep} mm)")
        };
        Some((say(Language::English), say(Language::German)))
    });
    let words: Vec<(String, String)> = words.collect();
    if words.is_empty() {
        return None;
    }
    let (en, de) = named(words.into_iter());
    Some(Message::new(
        format!("Bores that came out at the far side and no longer do, their depth stays: {en}"),
        format!(
            "Bohrungen, die am anderen Ende herauskamen und jetzt nicht mehr, ihre Tiefe bleibt: {de}"
        ),
    ))
}

/// The frame and the length of a beam between `start` and `end`, turned to `up` and raised by `pitch`.
pub(crate) fn lying(args: &Args) -> Result<(Frame, f64), CommandError> {
    let start = need(args.vector("start"), "start")?;
    let end = need(args.vector("end"), "end")?;
    let axis = end - start;
    let length = axis.length();
    if length < frato_geom::POINT_TOLERANCE {
        return Err(bad(
            "end",
            "start and end are the same point",
            "Anfang und Ende sind derselbe Punkt",
        ));
    }
    let x = match args.number("pitch") {
        Some(_) if axis.z.abs() > frato_geom::POINT_TOLERANCE => {
            return Err(bad(
                "pitch",
                "start and end must be at the same height if a pitch is given",
                "Mit einer Neigung müssen Anfang und Ende gleich hoch liegen",
            ));
        }
        Some(pitch) => (axis / length) * pitch.cos() + DVec3::Z * pitch.sin(),
        None => axis / length,
    };
    let frame = beam_frame(start, x, args.vector("up"))?;
    Ok((frame, length))
}

/// Puts a new beam into the model. It is made as asked; one of the same size at the same place is told.
pub(crate) fn add_beam(
    doc: &mut Doc,
    element: Element,
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    let twin = twin_of(&doc.model, &element);
    let id = doc.model.add_element(element).map_err(model_error)?;
    outcome.value = json!({ "element": id.0 });
    if let Some(twin) = twin {
        outcome.notes.push(Message::new(
            format!("{twin} has the same section, place and length: now there are two."),
            format!(
                "{twin} hat denselben Querschnitt, denselben Platz und dieselbe Länge: jetzt liegen zwei da."
            ),
        ));
    }
    Ok(())
}

/// The colour from the arguments; `None` if there is none or if it is to be taken away.
pub(crate) fn colour_of(args: &Args) -> Result<Option<[u8; 3]>, CommandError> {
    let read = colour::read(args.text("colour").unwrap_or_default());
    read.map_err(|why| bad("colour", why.en, why.de))
}

/// Name, material and colour from the arguments, else from the element it is made like.
pub(crate) fn take_attributes(
    element: &mut Element,
    args: &Args,
    like: Option<&Element>,
) -> Result<(), CommandError> {
    let pick = |name: &str, from_like: Option<&String>| match (args.given(name), from_like) {
        (false, Some(text)) => text.clone(),
        _ => args.text(name).unwrap_or_default().to_owned(),
    };
    element.attributes.name = pick("name", like.map(|e| &e.attributes.name));
    element.attributes.material = pick("material", like.map(|e| &e.attributes.material));
    element.attributes.colour = match (args.given("colour"), like) {
        (false, Some(like)) => like.attributes.colour,
        _ => colour_of(args)?,
    };
    Ok(())
}

/// Length along X and width along Y of the bounding rectangle of an outline.
pub(crate) fn panel_extent(outline: &Region) -> (f64, f64) {
    let (mut low, mut high) = (
        frato_geom::DVec2::splat(f64::MAX),
        frato_geom::DVec2::splat(f64::MIN),
    );
    for corner in outline.outer() {
        low = low.min(*corner);
        high = high.max(*corner);
    }
    ((high.x - low.x).max(0.0), (high.y - low.y).max(0.0))
}

fn attribute_name(field: &str) -> Message {
    match field {
        "name" => Message::new("Change name", "Name ändern"),
        "group" => Message::new("Change group", "Gruppe ändern"),
        "subgroup" => Message::new("Change subgroup", "Untergruppe ändern"),
        "material" => Message::new("Change material", "Material ändern"),
        "comment" => Message::new("Change comment", "Bemerkung ändern"),
        "colour" => Message::new("Change colour", "Farbe ändern"),
        "section" => Message::new("Change section", "Querschnitt ändern"),
        "length" => Message::new("Change length", "Länge ändern"),
        "width" => Message::new("Change width", "Breite ändern"),
        "height" => Message::new("Change height", "Höhe ändern"),
        "bought" => Message::new("Change bought mark", "Kaufteil-Markierung ändern"),
        _ => Message::new("Change auxiliary mark", "Hilfsholz-Markierung ändern"),
    }
}

/// Facts of this edit only. Keep the actual notices: a rebuild may
/// discard its remarks or be tried on a copy whose notes never go out.
#[derive(Debug, Clone, Default)]
pub(crate) struct Receipts {
    retired: BTreeSet<JointId>,
    replacements: Vec<(JointId, JointId)>,
    notices: Vec<(Message, Vec<JointId>)>,
}

impl PartialEq for Receipts {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Receipts {
    pub fn include(&mut self, other: Self) {
        self.retired.extend(other.retired);
        self.replacements.extend(other.replacements);
        self.notices.extend(other.notices);
    }

    pub fn retire(&mut self, id: JointId) {
        self.retired.insert(id);
    }

    pub fn replace(&mut self, old: JointId, new: JointId) {
        self.replacements.push((old, new));
    }

    /// Just after the notice, with only the numbers it actually lists.
    pub fn named(&mut self, notes: &[Message], ids: impl IntoIterator<Item = JointId>) {
        if let Some(note) = notes.last() {
            self.notices.push((note.clone(), ids.into_iter().collect()));
        }
    }

    fn say(self, before: &Doc, after: &Model, outcome: &mut Outcome) {
        let removed = outcome.removed.iter().filter_map(|item| match item {
            ObjectRef::Joint(id) => Some(JointId(*id)),
            _ => None,
        });
        let mut removed = removed.peekable();
        if removed.peek().is_none() {
            return;
        }
        let mut known = before.made_joints();
        known.extend(self.retired);
        // Several lengths of one edge can be joined in succession.
        let mut carried = BTreeSet::new();
        for (old, new) in self.replacements.into_iter().rev() {
            if after.joint(new).is_some() || carried.contains(&new) {
                carried.insert(old);
            }
        }
        known.extend(carried);
        let sent: BTreeSet<_> = outcome.notes.iter().map(|n| (&n.en, &n.de)).collect();
        for (note, ids) in self.notices {
            if sent.contains(&(&note.en, &note.de)) {
                known.extend(ids);
            }
        }
        let lost = removed.filter(|id| !known.contains(id));
        let jobs = lost.filter_map(|id| before.model.joint(id));
        let jobs: Vec<_> = jobs
            .map(|j| format!("{} ({})", j.id, names(&before.model, &j.elements())))
            .collect();
        if !jobs.is_empty() {
            let more = jobs.len().saturating_sub(MOST_NAMED);
            let shown = jobs
                .iter()
                .take(MOST_NAMED)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ");
            let (en, de) = if more == 0 {
                (shown.clone(), shown)
            } else {
                for group in jobs.chunks(MOST_NAMED) {
                    let list = group.join("; ");
                    outcome.details.push(Message::new(
                        format!("Lost work and former timbers: {list}."),
                        format!("Entfallene Bearbeitungen und bisherige Hölzer: {list}."),
                    ));
                }
                (
                    format!("{shown} and {more} more"),
                    format!("{shown} und {more} weitere"),
                )
            };
            // Some callers show only the first few notes.
            outcome.notes.insert(0, Message::new(
                format!("Work by hand is gone. Undo brings it back. Joint numbers and their former timbers: {en}."),
                format!("Bearbeitungen von Hand sind entfallen. Rückgängig holt sie zurück. Verbindungsnummern und ihre bisherigen Hölzer: {de}."),
            ).warning());
        }
    }
}

fn check_work(model: &Model, joint: &Joint) -> Result<(), CommandError> {
    model.check_joint_record(joint).map_err(|why| {
        let id = joint.id;
        let part = match why {
            ModelError::UnknownElement(part) => model.called(part),
            _ => joint.elements().into_iter().map(|p| model.called(p)).collect::<Vec<_>>().join(", "),
        };
        refused(
            format!("Joint {id} ({part}): the work no longer fits its timbers or its stop. Nothing changed."),
            format!("Verbindung {id} ({part}): Die Bearbeitung passt nicht mehr zu ihren Hölzern oder ihrem Anschlag. Nichts geändert."),
        )
    })
}

/// Settles the model's fixings and cuts, also when a join is tried on a copy.
pub(crate) fn finish_model_change(
    before: &Doc,
    doc: &mut Doc,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    element_screws::follow(before, doc, notes)?;
    doc.model
        .centre_bolts(&before.model, &doc.centred_bolts)
        .map_err(model_error)?;
    doc.model.place_bores().map_err(model_error)?;
    Fit::say_bores(&before.model, &doc.model, notes);
    Fit::say_bolts(&before.model, doc, notes);
    let made = doc.constructions.iter().flat_map(Construction::joints);
    let made = made.chain(doc.element_screws.by_rule()).collect();
    Fit::say_strained(&before.model, &mut doc.model, &made, notes);
    Ok(())
}

/// Fills `created`, `changed` and `removed` from the difference between two states.
pub(crate) fn record_changes(before: &Doc, after: &Doc, outcome: &mut Outcome) {
    for (id, element) in after.model.elements() {
        match before.model.element(id) {
            None => outcome.created.push(ObjectRef::Element(id.0)),
            Some(old) if !std::ptr::eq(old, element) && old != element => {
                outcome.changed.push(ObjectRef::Element(id.0));
            }
            Some(_) => {}
        }
    }
    for (id, _) in before.model.elements() {
        if !after.contains(id) {
            outcome.removed.push(ObjectRef::Element(id.0));
        }
    }
    for joint in after.model.joints() {
        match before.model.joint(joint.id) {
            None => outcome.created.push(ObjectRef::Joint(joint.id.0)),
            Some(old) if !std::ptr::eq(old, joint) && old != joint => {
                outcome.changed.push(ObjectRef::Joint(joint.id.0));
            }
            Some(_) => {}
        }
    }
    for joint in before.model.joints() {
        if after.model.joint(joint.id).is_none() {
            outcome.removed.push(ObjectRef::Joint(joint.id.0));
        }
    }
    for (purpose, numbers) in &after.numbers {
        for (id, number) in numbers {
            if before.contains(*id) && before.number(purpose, *id) != Some(*number) {
                outcome.changed.push(ObjectRef::Element(id.0));
            }
        }
    }
    outcome.changed.sort();
    outcome.changed.dedup();
}

/// Where a beam from `start` along the unit vector `x` lies: the height side faces up, or towards `up`.
pub(crate) fn beam_frame(start: DVec3, x: DVec3, up: Option<DVec3>) -> Result<Frame, CommandError> {
    let mut hint = up.unwrap_or(DVec3::Z).cross(x);
    if hint.length() < 1e-9 {
        if up.is_some() {
            return Err(bad(
                "up",
                "the up direction must not run along the beam",
                "Die Richtung nach oben darf nicht entlang des Balkens laufen",
            ));
        }
        // An upright beam has no upper side; its height side faces along +Y.
        hint = DVec3::Y.cross(x);
    }
    Frame::new(start, x, hint).map_err(geometry_error)
}

/// Width and height as given, or else the section of the timber `like`, round if that one is.
pub(crate) fn section_of(args: &Args, like: Option<&Element>) -> Result<Section, CommandError> {
    let like_section = match like.map(|e| &e.kind) {
        Some(Kind::Beam { section, .. }) => Some(*section),
        Some(Kind::Body(body)) => Some(body.section),
        Some(Kind::Panel { .. }) => {
            return Err(bad(
                "like",
                "must be a beam, not a panel",
                "muss ein Balken sein, keine Platte",
            ));
        }
        None => None,
    };
    let given = |name: &str, from_like: Option<f64>| match (args.given(name), from_like) {
        (false, Some(value)) => Ok(value),
        _ => need(args.number(name), name),
    };
    match like_section {
        Some(Section::Round { diameter }) if !args.given("width") && !args.given("height") => {
            Ok(Section::Round { diameter })
        }
        other => Ok(Section::Rect {
            width: given("width", other.map(|s| s.width()))?,
            height: given("height", other.map(|s| s.height()))?,
        }),
    }
}

/// A timber of the same size at the same place, by its name.
pub(crate) fn twin_of(model: &Model, new: &Element) -> Option<String> {
    let mut others = model.elements();
    let (id, _) = others.find(|(_, other)| is_twin(new, other))?;
    Some(model.called(id))
}

/// Whether two beams have one section, one length and lie in one place, to a hundredth of a millimetre.
fn is_twin(new: &Element, other: &Element) -> bool {
    if !(new.has_free_length() && other.has_free_length()) {
        return false;
    }
    let same = |a: f64, b: f64| (a - b).abs() < 0.01;
    let (a, b) = (&new.frame, &other.frame);
    let near = |p: DVec3, q: DVec3| (p - q).length() < 0.01;
    new.section() == other.section()
        && new.profile() == other.profile()
        && same(new.length(), other.length())
        && near(a.origin(), b.origin())
        && near(a.x(), b.x())
        && near(a.y(), b.y())
}

/// Says how many dimensions went because the timbers they measured are gone.
fn say_dimensions_gone(count: usize) -> Option<Message> {
    let is_one = count == 1;
    (count > 0).then(|| {
        Message::new(
            format!(
                "{count} {} went with what {} measured.",
                plural(count, "dimension", "dimensions"),
                plural(count, "it", "they")
            ),
            if is_one {
                "Eine Bemaßung ist mit entfallen.".to_owned()
            } else {
                format!("{count} Bemaßungen sind mit entfallen.")
            },
        )
    })
}

/// How many parts a name has chosen.
fn called_so(name: &str, count: usize, mode: &str) -> Message {
    let name = shorten(name);
    let (en, de) = match mode {
        "add" => ("added to the selection", "dazugewählt"),
        "remove" => ("taken out of the selection", "aus der Auswahl genommen"),
        _ => ("selected", "gewählt"),
    };
    Message::new(
        format!(
            "{count} {} with “{name}” in the name {en}.",
            plural(count, "part", "parts")
        ),
        format!(
            "{count} {} mit „{name}“ im Namen {de}.",
            plural(count, "Teil", "Teile")
        ),
    )
}

#[cfg(all(test, feature = "kernel"))]
#[allow(clippy::unwrap_used, clippy::panic)]
mod transaction {
    use super::*;
    use frato_command::CommandHost;
    use frato_timber::{Binding, EdgeStop, FurtherPiece};

    fn wall() -> Session {
        let mut s = Session::new(Arc::new(crate::KernelGeometry));
        s.execute(
            "wall.create",
            &json!({"start":[0,0,0],"end":[6000,0,0],"build_up":"frame"}),
        )
        .unwrap();
        s.execute("edit.select", &json!({"elements":[1]})).unwrap();
        s
    }

    #[test]
    fn only_unexplained_losses_warn_even_when_the_count_stays_the_same() {
        let mut s = wall();
        for at in [500, 1000] {
            s.execute(
                "joint.recess",
                &json!({"elements":[1],"side":"top","at":at,"length":60,"depth":12}),
            )
            .unwrap();
        }
        s.execute("joint.edit", &json!({"joint":1,"enabled":false}))
            .unwrap();
        s.execute("floor.create",&json!({"outline":[[0,0,0],[6000,0,0],[6000,4000,0],[0,4000,0]],"height":2500,"along":[0,1,0],"spacing":500,"above":"none"})).unwrap();
        s.execute(
            "floor.opening",
            &json!({"floor":1,"at":[2750,2000,0],"width":900,"length":1200}),
        )
        .unwrap();
        let made = s.history.state().made_joints();
        assert!(made.contains(&JointId(3)));
        let name = || Message::new("Change", "Ändern");
        let alarms = |out: &Outcome| {
            out.notes
                .iter()
                .filter(|n| n.en.starts_with("Work by hand is gone"))
                .cloned()
                .collect::<Vec<_>>()
        };
        let count = s.history.state().model.joints().count();
        // A receipt on a refused working copy cannot cover the loss in the next edit.
        let failed = s.bring(name(), None, |doc, _| {
            doc.receipts.retire(JointId(2));
            Err(refused("Stop", "Halt"))
        });
        assert!(failed.is_err());
        for case in [
            "balanced",
            "disabled",
            "filtered",
            "replacement",
            "failed replacement",
            "both",
        ] {
            let out = s
                .bring(name(), None, |doc, out| {
                    let id = JointId(if case == "disabled" { 1 } else { 2 });
                    let cut = doc.model.remove_joint(id).unwrap();
                    out.notes
                        .push(Message::new("Other loss", "Anderer Verlust"));
                    match case {
                        "balanced" => {
                            let other = doc.model.remove_joint(JointId(3)).unwrap();
                            doc.model.add_joint(other.params).unwrap();
                            doc.model.add_joint(cut.params).unwrap();
                        }
                        "filtered" => {
                            doc.receipts.named(&out.notes, [id]);
                            out.notes.clear();
                        }
                        "replacement" | "failed replacement" => {
                            let new = doc.model.add_joint(cut.params).unwrap();
                            doc.receipts.replace(id, new);
                            if case == "failed replacement" {
                                doc.model.remove_joint(new).unwrap();
                            }
                        }
                        "both" => {
                            doc.model.remove_joint(JointId(1)).unwrap();
                        }
                        _ => {}
                    }
                    Ok(())
                })
                .unwrap();
            let found = alarms(&out);
            if case == "balanced" {
                assert_eq!(s.history.state().model.joints().count(), count);
            }
            assert_eq!(
                found.len(),
                usize::from(case != "replacement"),
                "{case}: {out:?}"
            );
            if let Some(note) = found.first() {
                let expected = match case {
                    "disabled" => "#1 (#1 Schwelle)",
                    "both" => "#1 (#1 Schwelle); #2 (#1 Schwelle)",
                    _ => "#2 (#1 Schwelle)",
                };
                assert!(
                    note.is_warning
                        && note.en.ends_with(&format!(": {expected}."))
                        && note.de.ends_with(&format!(": {expected}.")),
                    "{case}: {note:?}"
                );
            }
            for cmd in ["edit.undo", "edit.redo", "edit.undo"] {
                assert!(alarms(&s.execute(cmd, &json!({})).unwrap()).is_empty());
            }
        }
        for (cmd, args) in [
            ("joint.delete", json!({"joint":2})),
            ("edit.delete", json!({"elements":[1]})),
        ] {
            let out = s.execute(cmd, &args).unwrap();
            assert!(alarms(&out).is_empty(), "{out:?}");
            s.execute("edit.undo", &json!({})).unwrap();
        }
    }

    #[test]
    fn bad_final_work_cannot_take_a_history_step() {
        let mut s = wall();
        s.execute("fastener.create", &json!({"kind":"screw","diameter":6,"hole":5,"length":40,"count":2,"along":[1,0,0],"spacing":1000,"only_selected":true,"start":[1000,0,30],"direction":[0,-1,0]})).unwrap();
        s.execute(
            "joint.end_cut",
            &json!({"element":1,"end":"end","tilt":0.3}),
        )
        .unwrap();
        s.history.mark_saved();
        let before = s.history.snapshot();
        let selection = s.selection();
        let steps = s.history.undo_len();
        for fault in ["stop", "duplicate", "missing piece"] {
            let result = s.bring(Message::new("Change", "Ändern"), None, |doc, out| {
                out.notes.push(Message::new("Discard", "Verwerfen"));
                let model = &mut doc.model;
                let mut row = model.remove_joint(JointId(1)).unwrap();
                if fault == "missing piece" {
                    // put_back_joint checks the main timber, not a further piece.
                    let mut cut = model.remove_joint(JointId(2)).unwrap();
                    cut.enabled = false;
                    cut.pieces.push(FurtherPiece {
                        of: ElementId(1),
                        id: ElementId(999),
                    });
                    model.put_back_joint(cut).unwrap();
                    return Ok(());
                }
                // The setters would already tidy or refuse these. Pass the
                // would-be final record straight to the transaction's check.
                let JointParams::Fastener(p) = &mut row.params else {
                    panic!()
                };
                p.elements
                    .push(ElementId(if fault == "stop" { 2 } else { 1 }));
                row.bound = (fault == "stop").then_some(Binding::Single {
                    to: EdgeStop::LineStart,
                });
                check_work(model, &row)
            });
            let CommandError::Refused(reason) = result.unwrap_err() else {
                panic!()
            };
            let (id, part) = if fault == "missing piece" {
                (2, 999)
            } else {
                (1, 1)
            };
            assert!(
                reason.en.contains(&format!("Joint #{id} (#{part}")),
                "{reason:?}"
            );
            assert!(reason.de.contains(&format!("Verbindung #{id} (#{part}")));
            assert!(Arc::ptr_eq(&before, &s.history.snapshot()));
            assert_eq!(s.history.undo_len(), steps);
            assert!(!s.history.modified());
            assert_eq!(s.selection(), selection);
        }
    }
}
