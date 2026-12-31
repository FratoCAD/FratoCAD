//! The sheet of a single part as a plan that is kept: how it lies beside the places of its views, for which parts it is,
//! and what becomes of it when its part goes.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use frato_command::{CommandError, Message, Outcome, plural};
use frato_drawing::{
    Arrangement, CutMoves, DrawingError, Edits, Feature, Language, LengthRows, MAX_SIZE,
    PartArrangement, PartThen, Renamed, Sheet, SheetSettings, SheetView,
};
use frato_geom::{DVec2, DVec3, Frame, Plane};
use frato_timber::{ElementId, JointId, Model};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::anchor::On;
use super::commands::{free_among, with_ids};
use super::picture::{Page, why};
use super::plan_sets::{Says, named_first, undrawn_parts};
use super::seen::Ask;
use super::seen::Seen;
use super::stored::{Drawing, FARTHEST, MOST_DRAWINGS, one_line};
use crate::commands::refused;
use crate::doc::{Doc, PRODUCTION};
use crate::params::{Args, MAX_KEY, bad};
use crate::permit::Shared;
use crate::plan_sheets::Request;
use crate::session::Session;
use crate::sheets::Print;
use crate::sheets::kept::{Equals, Groups, Heir, said_heir};
use crate::sheets::{blank_of, maker_of};

/// Most breaks of one timber, equal parts that a sheet remembers, and views of a part.
const MOST_BREAKS: usize = 4096;
const MOST_EQUALS: usize = 10_000;
const MOST_VIEWS: usize = 7;
/// A message names so many parts at most.
const MOST_NAMED: usize = 5;

/// How the dimensions of the length stand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Rows {
    /// Above and below, in as many rows as they need.
    #[default]
    Full,
    /// Above and below, in one row each.
    One,
    Below,
}

/// What the sheet of a part keeps beside the places of its views, as [`PartArrangement`] has it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct PartLayout {
    /// Width and height of the small picture, in mm.
    #[serde(default)]
    picture: [f64; 2],
    #[serde(default)]
    rows: Rows,
    /// From where to where the timber is left out, in mm on its axis.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    breaks: Vec<[f64; 2]>,
    /// The views that had no room when it was laid out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    without: Vec<String>,
    /// The elements that it was for when somebody last worked on it. It says so when one of them is not equal any more.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    equals: BTreeSet<u64>,
    #[serde(flatten)]
    rest: BTreeMap<String, Value>,
}

impl PartLayout {
    fn is_sound(&self) -> bool {
        let mut last = -MAX_SIZE;
        let is_risen = self.breaks.iter().all(|[from, to]| {
            let is_next = last <= *from && from < to && *to <= MAX_SIZE;
            last = *to;
            is_next
        });
        let has_keys = self
            .without
            .iter()
            .all(|key| key.chars().count() <= MAX_KEY);
        is_risen
            && self
                .picture
                .iter()
                .all(|own| (0.0..=FARTHEST).contains(own))
            && self.breaks.len() <= MOST_BREAKS
            && self.without.len() <= MOST_VIEWS
            && has_keys
            && self.equals.len() <= MOST_EQUALS
    }

    /// What a file says, if it makes sense.
    pub(super) fn from_file(value: &Value) -> Option<Self> {
        // Not even read if it is longer than it can be.
        let is_long = |name: &str, most: usize| {
            let list = value.get(name).and_then(Value::as_array);
            list.is_some_and(|list| list.len() > most)
        };
        if is_long("breaks", MOST_BREAKS) || is_long("equals", MOST_EQUALS) {
            return None;
        }
        Self::deserialize(value).ok().filter(Self::is_sound)
    }

    fn arrangement(&self, sheet: Arrangement) -> PartArrangement {
        PartArrangement {
            sheet,
            picture: DVec2::from_array(self.picture),
            rows: match self.rows {
                Rows::Full => LengthRows::Full,
                Rows::One => LengthRows::One,
                Rows::Below => LengthRows::Below,
            },
            breaks: self.breaks.iter().map(|[from, to]| (*from, *to)).collect(),
        }
    }

    /// Takes over how a sheet was drawn.
    fn lie_as(&mut self, own: &PartArrangement) {
        self.picture = own.picture.to_array();
        self.rows = match own.rows {
            LengthRows::Full => Rows::Full,
            LengthRows::One => Rows::One,
            LengthRows::Below => Rows::Below,
        };
        self.breaks = own.breaks.iter().map(|(from, to)| [*from, *to]).collect();
    }

    /// Whether the program itself left this view out, so that there is nothing to say of it.
    pub(super) fn leaves_out(&self, key: &str) -> bool {
        self.without.iter().any(|own| own == key)
    }
}

impl Drawing {
    /// The element whose sheet it is, if it is that of a single part.
    pub(crate) fn part_shown(&self) -> Option<u64> {
        let scope = self.recipe.get("scope")?;
        let is_part = scope.get("by").and_then(Value::as_str) == Some("part");
        scope.get("of")?.as_u64().filter(|_| is_part)
    }

    /// The elements that the sheet of a part was for when somebody last worked on it.
    pub(super) fn equals_known(&self) -> impl Iterator<Item = u64> + '_ {
        self.part.iter().flat_map(|own| own.equals.iter().copied())
    }

    /// Takes over the breaks and what else a sheet of a part has beside its views.
    pub(super) fn lie_as_part(&mut self, sheet: &Sheet) {
        if let Some(own) = &sheet.part {
            self.part.get_or_insert_default().lie_as(own);
        }
    }

    /// Remembers which views had no room when the program laid the sheet out.
    pub(super) fn know_views(&mut self, seen: &Seen) {
        let missing = seen.views().into_iter().map(|(key, _)| key);
        let missing = missing.filter(|key| self.view(key).is_none()).collect();
        if let Some(own) = &mut self.part {
            own.without = missing;
        }
    }

    /// Remembers for which parts it is. With `anew` only for those of now.
    pub(super) fn know_equals(&mut self, seen: &Seen, anew: bool) {
        let equals = seen.equals().map(|own| own.ids.as_slice());
        let (Some(own), Some(now)) = (&mut self.part, equals) else {
            return;
        };
        if anew {
            own.equals.clear();
        }
        let room = MOST_EQUALS.saturating_sub(own.equals.len());
        let new: Vec<u64> = now
            .iter()
            .copied()
            .filter(|id| !own.equals.contains(id))
            .take(room)
            .collect();
        own.equals.extend(new);
    }

    /// Draws it with its views where they stand.
    pub(super) fn drawn(
        &self,
        (seen, says): (&Seen, &Says),
        settings: &SheetSettings,
        arrangement: Arrangement,
        edits: &Edits<'_>,
    ) -> Result<Sheet, DrawingError> {
        if self.part_shown().is_none() {
            return seen.with(|whole| says.on(whole).arranged(settings, &arrangement, edits));
        }
        let own = self.part.clone().unwrap_or_default();
        let own = own.arrangement(arrangement);
        seen.with(|whole| whole.arranged_part(settings, &own, edits))
    }

    /// Lets it go on with an equal part. What hangs on the old one hangs at the same places of the new one.
    fn go_over(&mut self, from: u64, to: u64, parts: Option<(&PartThen, &PartThen)>) {
        let scope = self
            .recipe
            .get_mut("scope")
            .and_then(|own| own.get_mut("of"));
        if let Some(scope) = scope {
            *scope = Value::from(to);
        }
        for own in &mut self.own {
            if let Some(hold) = &mut own.hold {
                hold.hand_over(from, to);
            }
            for place in own.kind.places_mut() {
                if let On::Cut { cut } = &mut **place
                    && cut.element == from
                {
                    let maker = parts.and_then(|(old, new)| cut.key().on_equal(old, new));
                    if let Some(maker) = maker {
                        cut.element = to;
                        cut.joint = maker.joint;
                        cut.partner = maker.partner;
                        cut.role = maker.role;
                    }
                } else {
                    place.hand_over(from, to);
                }
            }
        }
        for change in self.changes.values_mut() {
            let places = change.add.iter_mut().chain(&mut change.drop);
            places.for_each(|place| place.hand_over(from, to));
        }
        for view in &mut self.views {
            let cuts = view.cut.iter_mut().chain(&mut view.seen_from);
            let places = cuts.map(|cut| &mut cut.at);
            let places = places.chain(view.piece.iter_mut().map(|piece| &mut piece.at));
            places.for_each(|place| place.hand_over(from, to));
        }
    }
}

/// The names of the first of these parts.
fn called(ids: &[u64], model: &Model) -> String {
    let own = ids.iter().take(MOST_NAMED);
    let own = own.map(|id| model.called(ElementId(*id)));
    let more = (ids.len() > MOST_NAMED).then(|| "…".to_owned());
    own.chain(more).collect::<Vec<_>>().join(", ")
}

/// What to say about the parts that the sheet is for, and about its breaks.
pub(super) fn said_of_part(
    drawing: &Drawing,
    sheet: &Sheet,
    equals: Option<&Equals>,
    model: &Model,
) -> Vec<Message> {
    let mut said = Vec::new();
    let (Some(own), Some(id)) = (&drawing.part, drawing.part_shown()) else {
        return said;
    };
    if let Some(equals) = equals {
        let other = own.equals.iter().copied();
        let other =
            other.filter(|id| !equals.ids.contains(id) && model.element(ElementId(*id)).is_some());
        let other: Vec<u64> = other.collect();
        if !other.is_empty() {
            let names = called(&other, model);
            let (one, count) = (model.called(ElementId(id)), equals.ids.len());
            said.push(Message::new(
                format!(
                    "{names} {} not equal any more. This sheet stays with {one} and is for {count} {} now; drawplan parts= makes one for the others.",
                    plural(other.len(), "is", "are"),
                    plural(count, "piece", "pieces"),
                ),
                format!(
                    "{names} {} nicht mehr gleich. Dieses Blatt bleibt bei {one} und gilt jetzt für {count} Stück; „planzeichnen teile=“ legt eines für die anderen an.",
                    plural(other.len(), "ist", "sind"),
                ),
            ));
        }
    }
    let gave_way = [
        (
            &sheet.opened,
            "the timber is worked in it now",
            "das Holz dort jetzt bearbeitet ist",
        ),
        (
            &sheet.passed,
            "the timber ends in it or before it now",
            "das Holz jetzt dort oder schon davor endet",
        ),
    ];
    for (breaks, why, warum) in gave_way {
        let count = breaks.len();
        if count == 0 {
            continue;
        }
        said.push(Message::new(
            format!(
                "{count} {} gone or shorter, because {why}. arrangeplan lays the sheet out anew.",
                plural(count, "break is", "breaks are"),
            ),
            format!(
                "{count} {} weg oder kürzer, weil {warum}. „plananordnen“ ordnet das Blatt neu an.",
                plural(count, "Unterbrechung ist", "Unterbrechungen sind"),
            ),
        ));
    }
    said
}

/// The cuts of an element for the names on its sheet.
fn part_then(model: &Model, id: ElementId) -> Option<PartThen> {
    let (element, part) = (model.element(id)?, model.part(id).ok()?);
    let (blank, start) = blank_of(&part);
    let cuts = part.cuts.iter().map(|own| &own.cut);
    let features = Feature::from_cuts(&blank, start, cuts).ok()?;
    let makers = part.cuts.iter().map(maker_of);
    Some(PartThen {
        frame: element.frame.moved(-element.frame.x() * start).ok()?,
        blank,
        cuts: makers.zip(features).collect(),
    })
}

/// Whether the timber lies in its frame another way than before, and not only a little askew.
fn is_turned([old, new]: [&Frame; 2]) -> bool {
    let axes = [(old.x(), new.x()), (old.y(), new.y()), (old.z(), new.z())];
    axes.iter().any(|(old, new)| old.dot(*new) < 0.7)
}

/// What cannot be done on the sheet of a part.
pub(super) fn refuse_on_part(drawing: &Drawing) -> Result<(), CommandError> {
    if drawing.part_shown().is_none() {
        return Ok(());
    }
    Err(refused(
        "This is the sheet of a single part: its views and its own dimensions are given. Things on it can be moved and hidden (hideinplan, also a whole view), and dimensions, lines and texts of your own be added. drawplan without parts= makes a plan that takes other views and settings.",
        "Das ist das Blatt eines einzelnen Teils: Seine Ansichten und seine eigenen Maße stehen fest. Verschieben und Ausblenden geht („implanausblenden“, auch eine ganze Ansicht), ebenso eigene Maße, Linien und Texte. „planzeichnen“ ohne „teile=“ legt einen Plan an, der andere Ansichten und Einstellungen aufnimmt.",
    ))
}

/// The small picture of a part is no view that something can be put into.
pub(super) fn refuse_in_picture(page: &Page, view: &SheetView) -> Result<(), CommandError> {
    let planes = page.seen.planes();
    if page.drawing.part_shown().is_none() || planes.iter().any(|(key, ..)| *key == view.key) {
        return Ok(());
    }
    Err(refused(
        "Nothing can be measured or drawn in the small picture. Take one of the sides, or put it on the sheet itself with on=sheet.",
        "Im kleinen Bild lässt sich nichts messen und nichts zeichnen. Nimm eine der Seiten, oder setze es mit „auf=blatt“ auf das Blatt selbst.",
    ))
}

/// What belongs to other plans than the sheets of parts.
const OF_PLANS: [&str; 9] = [
    "views",
    "section",
    "depth",
    "layers",
    "hidden",
    "bores",
    "fasteners",
    "fasteners_measured",
    "sheathing",
];

/// A sheet that is to be made: the element, what was chosen about the paper, and the part number under which it was
/// printed before.
pub(super) type Job = (u64, Print, Option<u32>);
/// Sheets that were drawn, and the parts that could not be, with the reason.
pub(super) type DrawnParts = (Vec<(Drawing, Ask, Arc<Seen>)>, Vec<(String, CommandError)>);

impl Session {
    /// Why the sheet of a part shows nothing now, if it waits for its timber.
    pub(super) fn waits_for(&self, drawing: &Drawing, shared: &Shared) -> Option<Message> {
        let error = self.why_no_sheet(drawing.part_shown()?, shared)?;
        Some(why(&error))
    }

    /// Of these elements those whose sheet is not kept yet, and the sheets that are.
    fn not_kept(&self, ids: Vec<u64>, shared: &Shared) -> (Vec<u64>, Vec<(u64, String)>) {
        let all = &self.history.state().drawings;
        let (mut new, mut kept) = (Vec::new(), Vec::new());
        for id in ids {
            let equals = self.equals_of(id, shared).unwrap_or_default().ids;
            let mut known = all.iter().filter(|own| {
                let shown = own.part_shown();
                shown.is_some_and(|id| equals.contains(&id))
            });
            match known.next() {
                Some(own) => kept.push((own.id, format!("{} (Plan {})", own.name, own.id))),
                None => new.push(id),
            }
        }
        (new, kept)
    }

    /// Makes a plan of the sheet of each kind of equal parts among these elements, or among all of them if it names none.
    pub(super) fn keep_parts(
        &mut self,
        args: &Args,
        ids: &BTreeSet<u64>,
        print: Print,
    ) -> Result<Outcome, CommandError> {
        let other = OF_PLANS.iter().chain(&["elements"]);
        if let Some(name) = other.into_iter().find(|name| args.given(name)) {
            return Err(bad(
                name,
                "does not go with `parts`: the sheet of a single part is always drawn in the same way",
                "Das geht nicht zusammen mit „teile“: Das Blatt eines einzelnen Teils wird immer gleich gezeichnet",
            ));
        }
        let shared = Shared::new(false);
        let (first, mut request) = self.one_of_each(ids, &shared)?;
        let (new, kept) = self.not_kept(first, &shared);
        let jobs = new.into_iter().map(|id| (id, print, None)).collect();
        let check = (self.groups_in(&shared)?, &mut request);
        let mut outcome = self
            .keep_sheets(args, jobs, &kept, Some(check))
            .map_err(|error| match error {
                CommandError::Refused(why) => request.refused(why.en, why.de),
                other => other,
            })?;
        request.report(&mut outcome);
        Ok(outcome)
    }

    /// Makes plans of the sheets of these part numbers as they were printed last.
    pub(super) fn keep_printed_parts(
        &mut self,
        args: &Args,
        numbers: &[u32],
    ) -> Result<Outcome, CommandError> {
        let shared = Shared::new(false);
        let (mut jobs, mut kept, mut gone) = (Vec::new(), Vec::new(), Vec::new());
        let mut guessed = None;
        for number in numbers {
            let ids = self.sheets_of_number(*number, &shared)?;
            if ids.is_empty() {
                gone.push(number.to_string());
                continue;
            }
            let known = self.history.state().printed_in.get(number).copied();
            let language = known.unwrap_or_else(|| self.sheet_language(args));
            let (new, own) = self.not_kept(ids, &shared);
            if known.is_none() && !new.is_empty() {
                guessed = Some(language);
            }
            let print = Print::of(args, language);
            jobs.extend(new.into_iter().map(|id| (id, print, Some(*number))));
            kept.extend(own);
        }
        let gone = (!gone.is_empty()).then(|| {
            let [en, de] = [Language::English, Language::German]
                .map(|language| named_first(gone.clone(), language));
            match gone.len() {
                1 => Message::new(
                    format!("There is no part {en} in the drawing any more."),
                    format!("Das Teil {de} gibt es in der Zeichnung nicht mehr."),
                ),
                _ => Message::new(
                    format!("These parts are not in the drawing any more: {en}."),
                    format!("Diese Teile gibt es in der Zeichnung nicht mehr: {de}."),
                ),
            }
        });
        if jobs.is_empty() && kept.is_empty() {
            return Err(gone.map_or_else(
                || {
                    refused(
                        "No sheet of a single part was printed from this drawing yet. partsheet prints them, and drawplan parts= keeps them without a print.",
                        "Aus dieser Zeichnung wurde noch kein Einzelteilblatt gedruckt. „einzelteil“ druckt sie, „planzeichnen teile=“ behält sie auch ohne Druck.",
                    )
                },
                CommandError::Refused,
            ));
        }
        let is_one = jobs.len() == 1;
        let mut outcome = self.keep_sheets(args, jobs, &kept, None)?;
        outcome.notes.extend(gone);
        outcome.notes.extend(guessed.map(|language| {
            let (en, de) = match language {
                Language::English => ("English", "Englisch"),
                Language::German => ("German", "Deutsch"),
            };
            if is_one {
                Message::new(
                    format!("The file does not say in which language this sheet was printed. The plan is in {en}; plansetup language= changes that."),
                    format!("In welcher Sprache dieses Blatt gedruckt wurde, steht nicht in der Datei. Der Plan ist auf {de}; „planeinstellen sprache=“ stellt ihn um."),
                )
            } else {
                Message::new(
                    format!("The file does not say in which language some of these sheets were printed. Their plans are in {en}; plansetup language= changes that."),
                    format!("In welcher Sprache einige dieser Blätter gedruckt wurden, steht nicht in der Datei. Ihre Pläne sind auf {de}; „planeinstellen sprache=“ stellt sie um."),
                )
            }
        }));
        Ok(outcome)
    }

    /// Refuses more sheets than the drawing takes, before any of them is drawn.
    pub(super) fn need_room_for_sheets(&self, new: usize, sets: usize) -> Result<(), CommandError> {
        let there = self.history.state().drawings.len();
        if new > 0 && there.saturating_add(new) > MOST_DRAWINGS {
            let (en, de) = match there {
                0 => Default::default(),
                _ => (
                    format!(" It has {there} already."),
                    format!(" {there} hat sie schon."),
                ),
            };
            return Err(refused(
                format!(
                    "That would be {new} new {}, and a drawing keeps {MOST_DRAWINGS} plans at most.{en} None was made. Choose the parts of one storey or one group, or print them with partsheet.",
                    plural(new, "sheet", "sheets")
                ),
                format!(
                    "{} {new} {}, und eine Zeichnung hält höchstens {MOST_DRAWINGS} Pläne.{de} Angelegt wurde keines. Wähle die Teile eines Geschosses oder einer Gruppe, oder drucke die Blätter mit „einzelteil“.",
                    plural(new, "Das wäre", "Das wären"),
                    plural(new, "neues Blatt", "neue Blätter")
                ),
            ));
        }
        self.need_room(new, sets)
    }

    /// Draws the sheets of parts for the first time. The names of the plans in `going` are free again.
    pub(super) fn draw_parts(
        &mut self,
        args: &Args,
        jobs: Vec<Job>,
        going: &BTreeSet<u64>,
    ) -> DrawnParts {
        self.draw_parts_tracking(args, jobs, going, &mut Vec::new())
    }

    fn draw_parts_tracking(
        &mut self,
        args: &Args,
        jobs: Vec<Job>,
        going: &BTreeSet<u64>,
        missed: &mut Vec<u64>,
    ) -> DrawnParts {
        let shared = Shared::new(true);
        let doc = self.history.snapshot();
        let others = doc.drawings.iter().filter(|own| !going.contains(&own.id));
        let mut taken: HashSet<String> = others.map(|own| own.name.clone()).collect();
        let given = args.text("name").map(one_line);
        let given = given.filter(|name| !name.is_empty());
        let (mut made, mut failed) = (Vec::new(), Vec::new());
        for (id, print, number) in jobs {
            let german = print.language == Language::German;
            let own = doc.number(PRODUCTION, ElementId(id)).or(number);
            let title = doc.name_of_part(id, own, german);
            let wanted = given.as_ref().unwrap_or(&title);
            let name = free_among(wanted, |name| taken.contains(name));
            let request = Request::part(name.clone(), german, id);
            let printed = number.and_then(|number| doc.printed.get(&number));
            // Several kinds of parts under one number have one print together. It is right for all of them or for none.
            let now = number.and_then(|number| self.print_of_number(number, &shared));
            let is_right = printed.zip(now).is_some_and(|(saved, raw)| {
                doc.print_state(saved, &raw) == crate::plan_sheets::drawing_list::State::Current
            });
            match self.first_drawn(request, print, &shared) {
                Ok((mut drawing, ask, seen)) => {
                    drawing.printed = printed.map(|old| match is_right {
                        true => doc.stamp(&seen.print(None).whole, false),
                        false => old.clone(),
                    });
                    // It follows the part as long as nobody calls it otherwise.
                    drawing.title = given.is_none().then_some(title);
                    taken.insert(name);
                    made.push((drawing, ask, seen));
                }
                Err(error) => {
                    missed.push(id);
                    failed.push((title, error));
                }
            }
        }
        (made, failed)
    }

    /// Draws sheets and keeps them in one step. `kept` are those that were there already.
    fn keep_sheets(
        &mut self,
        args: &Args,
        jobs: Vec<Job>,
        kept: &[(u64, String)],
        check: Option<(&Groups, &mut crate::sheets::SheetRequest)>,
    ) -> Result<Outcome, CommandError> {
        let doc = self.history.snapshot();
        let verify = |made: &[(Drawing, Ask, Arc<Seen>)], missed: Vec<u64>| {
            let Some((groups, request)) = check else {
                return Ok(());
            };
            let old = kept
                .iter()
                .filter_map(|(id, _)| doc.drawings.get(*id)?.part_shown());
            let new = made.iter().filter_map(|(own, _, _)| own.part_shown());
            let class = |id| groups.of(ElementId(id));
            for group in missed.into_iter().filter_map(class) {
                request.omit(group, "not drawn");
            }
            let sheets = old.chain(new).filter_map(class);
            request.check(&sheets.collect::<Vec<_>>())
        };
        if jobs.is_empty() {
            verify(&[], Vec::new())?;
            // Nothing changes, but whoever asks wants to see it: the window goes to the plan in the answer.
            let ids: Vec<u64> = kept.iter().map(|(id, _)| *id).collect();
            return Ok(Outcome {
                value: with_ids(&ids),
                notes: vec![self.said_kept(kept, None)],
                ..Outcome::default()
            });
        }
        self.need_room_for_sheets(jobs.len(), 1)?;
        let german = jobs
            .iter()
            .any(|(_, print, _)| print.language == Language::German);
        let loose = jobs
            .iter()
            .filter(|(id, _, number)| {
                number.is_none() && doc.number(PRODUCTION, ElementId(*id)).is_none()
            })
            .count();
        let mut missed = Vec::new();
        let (made, mut failed) =
            self.draw_parts_tracking(args, jobs, &BTreeSet::new(), &mut missed);
        verify(&made, missed)?;
        if made.is_empty() && !failed.is_empty() {
            return Err(failed.swap_remove(0).1);
        }
        let is_one = made.len() == 1;
        let name = if german {
            "Einzelteile"
        } else {
            "Single parts"
        };
        let name = self.free_set_name(name, None);
        let mut outcome = self.keep_made(made, Some(name))?;
        let set = outcome.value.get("set").and_then(Value::as_u64);
        if loose > 0 && !is_one {
            outcome.notes.push(Message::new(
                format!(
                    "{loose} of these parts {} no number yet. numbers gives {}, and the names of the sheets follow.",
                    plural(loose, "has", "have"),
                    plural(loose, "it one", "them theirs")
                ),
                format!(
                    "{loose} dieser Teile {} noch keine Nummer. „nummern“ nummeriert {}, und die Namen der Blätter folgen.",
                    plural(loose, "hat", "haben"),
                    plural(loose, "es", "sie")
                ),
            ));
        }
        outcome.notes.extend(undrawn_parts(&failed));
        outcome
            .notes
            .extend((!kept.is_empty()).then(|| self.said_kept(kept, set)));
        Ok(outcome)
    }

    /// The sheets that are kept already, as an answer, and those of them that do not lie in the set with the new ones.
    fn said_kept(&self, kept: &[(u64, String)], set: Option<u64>) -> Message {
        let drawings = &self.history.state().drawings;
        let names: Vec<String> = kept.iter().map(|(_, name)| name.clone()).collect();
        let [en, de] = [Language::English, Language::German]
            .map(|language| named_first(names.clone(), language));
        let mut said = match kept.len() {
            1 => Message::new(
                format!("Kept already: {en}. plancopy makes another one from it."),
                format!("Schon als Plan da: {de}. „plankopie“ macht daraus einen weiteren."),
            ),
            count => Message::new(
                format!("{count} sheets are kept already: {en}."),
                format!("{count} Blätter sind schon als Plan da: {de}."),
            ),
        };
        let set = set.and_then(|id| drawings.sets().iter().find(|own| own.id == id));
        if let Some(set) = set {
            let others = kept.iter().map(|(id, _)| *id);
            let others = others.filter(|id| drawings.set_of(*id).is_none());
            let others: Vec<String> = others.map(|id| id.to_string()).collect();
            if !others.is_empty() {
                let (add, set) = (others.join(","), self.set_typed(set));
                let count = others.len();
                said.en.push_str(&format!(
                    " {count} of them {} in no set; planset set={set} add={add} takes {} in.",
                    plural(count, "is", "are"),
                    plural(count, "it", "them")
                ));
                said.de.push_str(&format!(
                    " {count} davon {} in keinem Plansatz; „plansatz plansatz={set} dazu={add}“ nimmt {} auf.",
                    plural(count, "liegt", "liegen"),
                    plural(count, "es", "sie")
                ));
            }
        }
        said
    }

    /// The changes by hand on the sheets of parts stay at their faces when a timber gets another frame, as when its start and its
    /// end are exchanged, while a cut stays where it was. Where that face is not there any more they sleep.
    pub(crate) fn part_sheets_turn(
        &mut self,
        (name, step): (&Message, &str),
        before: &Doc,
        mirrored: Option<&(BTreeSet<ElementId>, Plane)>,
    ) {
        let doc = self.history.state();
        let frames = |id: ElementId| {
            Some([
                before.model.element(id)?.frame,
                doc.model.element(id)?.frame,
            ])
        };
        let mirror = |id: ElementId| {
            let own = mirrored.filter(|(ids, _)| ids.contains(&id));
            own.map(|(_, plane)| *plane)
        };
        let mut next = Vec::new();
        let mut known = BTreeMap::new();
        for own in doc.drawings.iter() {
            let mut changed = None;
            if own.own.iter().any(super::own::Own::has_cut) {
                let mut drawing = Drawing::clone(own);
                for place in drawing.own.iter_mut().flat_map(|own| own.kind.places_mut()) {
                    let On::Cut { cut } = &mut **place else {
                        continue;
                    };
                    let id = ElementId(cut.element);
                    let Some([old, new]) = frames(id) else {
                        continue;
                    };
                    let reflected = mirror(id);
                    if reflected.is_none() && old.x() == new.x() && old.y() == new.y() {
                        // A rotating guest can change which wall of its notch
                        // faces the end even while the host stands still.
                        let turns = |other: ElementId| {
                            mirror(other).is_some()
                                || frames(other)
                                    .is_some_and(|[a, b]| a.x() != b.x() || a.y() != b.y())
                        };
                        let turned = match cut.partner {
                            Some(other) => turns(ElementId(other)),
                            None => doc
                                .model
                                .joint(JointId(cut.joint))
                                .is_some_and(|joint| joint.elements().into_iter().any(turns)),
                        };
                        if !turned {
                            continue;
                        }
                    }
                    let parts = known.entry(id).or_insert_with(|| {
                        part_then(&before.model, id).zip(part_then(&doc.model, id))
                    });
                    let moves = match reflected {
                        Some(plane) => vec![CutMoves::Mirrored(plane)],
                        None => vec![CutMoves::Stays, CutMoves::Goes],
                    };
                    let key = parts
                        .as_ref()
                        .and_then(|(was, is)| cut.key().turned(was, is, &moves));
                    cut.turn(key);
                }
                if drawing.own != own.own {
                    changed = Some(drawing);
                }
            }
            let id = own.part_shown().map(ElementId);
            let turn = id
                .filter(|_| !own.changes.is_empty())
                .and_then(|id| Some((id, frames(id)?)));
            let Some((id, [old, new])) = turn.filter(|(id, [old, new])| {
                mirror(*id).is_some() || old.x() != new.x() || old.y() != new.y()
            }) else {
                next.extend(changed);
                continue;
            };
            let parts = (part_then(&before.model, id), part_then(&doc.model, id));
            let (Some(mut was), Some(is)) = parts else {
                next.extend(changed);
                continue;
            };
            // A small turn normally keeps every name. But a cut can vanish
            // between two such turns (e.g. timbers become parallel). Once
            // it returns, its old name alone no longer identifies a cheek.
            if mirror(id).is_none() && !is_turned([&old, &new]) {
                let present: BTreeSet<_> = is.cuts.iter().map(|(maker, _)| maker).collect();
                was.cuts.retain(|(maker, _)| !present.contains(maker));
                if was.cuts.is_empty() {
                    next.extend(changed);
                    continue;
                }
            }
            // The timbers of a joint that all make the same move take its cuts along.
            let goes = |other: ElementId| {
                frames(other).is_some_and(|[from, to]| {
                    let moved = |at: DVec3| new.point_to_world(old.point_to_local(at));
                    let ends = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z];
                    let ends = ends.map(|at| at * 100.0);
                    let away =
                        |at: DVec3| moved(from.point_to_world(at)).distance(to.point_to_world(at));
                    ends.into_iter().all(|at| away(at) < 0.02)
                })
            };
            let moves = |joint: u64| {
                let joint = doc.model.joint(JointId(joint));
                let others = joint.map(|joint| joint.elements()).unwrap_or_default();
                let mut others = others.iter().filter(|other| **other != id);
                let (along, all_go) = match mirror(id) {
                    Some(plane) => (
                        CutMoves::Mirrored(plane),
                        others.all(|other| mirror(*other).is_some()),
                    ),
                    None => (CutMoves::Goes, others.all(|other| goes(*other))),
                };
                if all_go {
                    vec![along, CutMoves::Stays]
                } else {
                    vec![CutMoves::Stays, along]
                }
            };
            let renamed = Renamed::new(&was, &is, moves);
            let mut turned = changed.unwrap_or_else(|| Drawing::clone(own));
            let changes = std::mem::take(&mut turned.changes).into_iter();
            turned.changes = changes
                .map(|(key, mut change)| {
                    let also = change.also.iter_mut();
                    also.for_each(|key| *key = renamed.key(key));
                    (renamed.key(&key), change)
                })
                .collect();
            if turned.changes != own.changes || turned.own != own.own {
                next.push(turned);
            }
        }
        if next.is_empty() {
            return;
        }
        // Nothing in this can fail.
        let _ = self
            .history
            .edit_merging(name.clone(), step, |doc: &mut Doc| {
                next.into_iter()
                    .for_each(|own| doc.drawings.put(own.into()));
                Ok::<(), CommandError>(())
            });
    }

    /// Lets the sheets of parts that are gone since `before` go on with an equal part. It belongs to the same step, and
    /// the solids have to be those of `before` still.
    pub(crate) fn part_sheets_go_over(
        &mut self,
        (name, step): (&Message, &str),
        before: &Doc,
        notes: &mut Vec<Message>,
    ) {
        let doc = self.history.state();
        let is_gone = |id: &u64| {
            let id = ElementId(*id);
            before.contains(id) && !doc.contains(id)
        };
        let gone = doc.drawings.iter().filter_map(|own| own.part_shown());
        let gone: BTreeSet<u64> = gone.filter(is_gone).collect();
        if gone.is_empty() {
            return;
        }
        let heirs = self.heirs(before, &gone);
        let mut next = Vec::new();
        for own in doc.drawings.iter() {
            let id = own.part_shown().unwrap_or_default();
            let Some(heir) = heirs.get(&id) else { continue };
            let (Heir::Goes(to) | Heir::IsTurned(to)) = heir;
            notes.push(said_heir(
                &own.name,
                &doc.model.called(ElementId(*to)),
                heir,
            ));
            if let Heir::Goes(to) = heir {
                let mut own = Drawing::clone(own);
                let parts = own
                    .own
                    .iter()
                    .any(super::own::Own::has_cut)
                    .then(|| {
                        part_then(&before.model, ElementId(id))
                            .zip(part_then(&doc.model, ElementId(*to)))
                    })
                    .flatten();
                own.go_over(id, *to, parts.as_ref().map(|(old, new)| (old, new)));
                next.push(own);
            }
        }
        if next.is_empty() {
            return;
        }
        // Nothing in this can fail.
        let _ = self
            .history
            .edit_merging(name.clone(), step, |doc: &mut Doc| {
                next.into_iter()
                    .for_each(|own| doc.drawings.put(own.into()));
                doc.part_sheets_follow_names();
                Ok::<(), CommandError>(())
            });
    }
}
