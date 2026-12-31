//! Drawing the plans on their pages, several on one sheet, and writing the file.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use frato_command::{CommandError, Message, Outcome, plural};
use frato_drawing::{
    DrawingError, Language, MAX_VIEWS, Orientation, Paper, PermitSheet, PlanInput, SeenPlan, Sheet,
    SheetHead, SheetSettings, plan_lists, shared_sheet,
};
use serde_json::json;

use super::coverage::element_plan;
use super::{MOST_PLANS, PrintedPlan, Request, Scope};
use crate::commands::refused;
use crate::ground_plan::USEFUL_GROUND;
use crate::permit::{PermitAsk, Shared, name_together, number_all, number_of, number_sheets};
use crate::session::Session;
use crate::sheets::{
    Format, Print, block_note, drawing_message, files_note, orientation_key, paper_key, parallel,
    write_sheets,
};

/// A plan is not drawn at a smaller scale than this on a sheet that the program chose, if a larger
/// sheet gives it room: A2 at 1:100 is better than A3 at 1:200.
const USEFUL_SCALE: f64 = 100.0;

/// What plans are drawn for.
pub(crate) enum For {
    /// A file. Each plan gets the number of its sheet.
    Print,
    /// To be kept in the drawing. The plans get no numbers: those come from the place in the set.
    Set {
        /// Plans of a permit that are there already.
        others: Vec<PermitAsk>,
        /// How many plans each sheet is to have, if that is settled.
        division: Option<Vec<usize>>,
        /// The smallest paper.
        from: Option<Paper>,
    },
}

/// Plans on their sheets.
pub(crate) struct DrawnPlans {
    /// Those that could be drawn, with their keys.
    pub inputs: Vec<(String, Request, PlanInput)>,
    /// What is seen of each, if they are to be kept.
    pub seen: Vec<SeenPlan>,
    pub pages: Vec<DrawnPage>,
    pub notes: Vec<Message>,
    /// What there is to say about each plan by its key, if they are to be kept.
    pub said: BTreeMap<String, Vec<Message>>,
    /// The others by their names, and why.
    pub failed: Vec<(String, Message)>,
}

pub(crate) struct DrawnPage {
    pub page: PageOf,
    pub paper: Paper,
    pub sheet: Sheet,
    /// The sheets with its part list.
    lists: Vec<Sheet>,
}

/// How the plans of a permit are put on sheets.
enum Division {
    /// As many of a kind on a sheet as fit.
    Fitting,
    Single,
    /// So many on each.
    Known(Vec<usize>),
}

/// Says that a plan is missing, and why.
pub(crate) fn said_undrawn((name, why): &(String, Message)) -> Message {
    Message::new(
        format!("The plan {name} could not be drawn: {}", why.en),
        format!("Der Plan {name} ließ sich nicht zeichnen: {}", why.de),
    )
}

/// Why there is no sheet at all.
pub(crate) fn none_drawn(failed: Vec<(String, Message)>) -> CommandError {
    let why = failed.into_iter().next();
    let why = why.map_or_else(|| Message::new("no plan", "kein Plan"), |(_, why)| why);
    refused(
        format!("No plan could be drawn: {}", why.en),
        format!("Es ließ sich kein Plan zeichnen: {}", why.de),
    )
}

impl Session {
    /// Works the plans out and draws them on their sheets, but writes no file. What cannot be drawn is told in `failed`.
    pub(crate) fn draw_plans(
        &self,
        requests: Vec<(String, Request)>,
        print: Print,
        used: For,
    ) -> Result<DrawnPlans, CommandError> {
        // What there is to say about plans, with the names of those it is about.
        let mut remarks: Vec<(String, Message)> = Vec::new();
        let mut said = BTreeMap::new();
        let mut inputs = Vec::new();
        let shared = Shared::new(true);
        let mut failed: Vec<(String, Message)> = Vec::new();
        for (key, request) in requests {
            let (input, own, _) = match self.plan_input(&request, &shared) {
                // The other plans of a permit are of use without it.
                Err(CommandError::Refused(why)) if request.permit.is_some() => {
                    // The name of the plan comes before the reason.
                    let own = |text: &str| {
                        let rest = text.strip_prefix(&format!("{}: ", request.name));
                        rest.unwrap_or(text).to_owned()
                    };
                    let why = Message::new(own(&why.en), own(&why.de));
                    failed.push((request.name, why));
                    continue;
                }
                own => own?,
            };
            if matches!(used, For::Set { .. }) {
                said.insert(key.clone(), own);
            } else {
                for note in own {
                    // The plans of a permit show one house, so many of them have the same to say.
                    let mut all = remarks.iter_mut();
                    let same = all.find(|own| request.permit.is_some() && own.1 == note);
                    if let Some((names, _)) = same {
                        names.push_str(", ");
                        names.push_str(&request.name);
                    } else {
                        remarks.push((request.name.clone(), note));
                    }
                }
            }
            inputs.push((key, request, input));
        }
        let remarks = remarks.into_iter().map(|(names, note)| {
            Message::new(
                format!("{names}: {}", note.en),
                format!("{names}: {}", note.de),
            )
        });
        let mut notes: Vec<Message> = remarks.collect();
        // Without a paper chosen a plan takes the first one that has room for all its dimensions and
        // numbers, from A3 up.
        let for_permit = inputs.iter().any(|(_, own, _)| own.permit.is_some());
        let sizes: &[Paper] = if for_permit && !print.together {
            &[Paper::A4, Paper::A3, Paper::A2, Paper::A1]
        } else {
            &[Paper::A3, Paper::A2, Paper::A1]
        };
        let mut candidates = self.papers(print, sizes);
        // Sheets that join others are no smaller than they are.
        if let For::Set {
            from: Some(from), ..
        } = &used
        {
            let area = |own: Paper| own.size().x;
            let is_smaller = |own: &SheetSettings| area(own.paper) < area(*from);
            if !candidates.iter().all(is_smaller) {
                candidates.retain(|own| !is_smaller(own));
            }
        }
        let language = print.language;
        let on_its_own = |(_, request, input): &(String, Request, PlanInput)| {
            let seen = SeenPlan::new(Arc::new(input.clone()), language)?;
            let (at, sheet) = on_the_best_paper(request, &seen, &candidates)?;
            let settings = candidates.get(at);
            let lists = settings.map(|settings| lists_behind(request, input, &sheet, settings));
            Ok((at, sheet, lists.transpose()?.unwrap_or_default()))
        };
        let mut seen = Vec::new();
        let drawn: Vec<Page> = if let For::Set {
            others, division, ..
        } = &used
        {
            let own = inputs.iter().filter_map(|(_, own, _)| own.permit);
            let asked = others.iter().copied().chain(own).map(Some).collect();
            let division = match division {
                Some(own) => Division::Known(own.clone()),
                None if print.together => Division::Fitting,
                None => Division::Single,
            };
            let (drawn, others) = drawn_shared(
                &mut inputs,
                (&candidates, language),
                (asked, &division),
                &mut seen,
            );
            failed.extend(others);
            drawn
        } else if for_permit {
            let (drawn, others) = if print.together {
                let asked = inputs.iter().map(|(_, own, _)| own.permit).collect();
                let (drawn, others) = drawn_shared(
                    &mut inputs,
                    (&candidates, language),
                    (asked, &Division::Fitting),
                    &mut Vec::new(),
                );
                let numbers = drawn.iter().map(|(page, _)| page.plans.clone());
                number_sheets(&mut inputs, &numbers.collect::<Vec<_>>());
                (drawn, others)
            } else {
                drawn_together(&mut inputs, &candidates, language)
            };
            failed.extend(others);
            drawn
        } else {
            own_pages(&inputs, parallel(&inputs, on_its_own))
        };
        let mut pages: Vec<DrawnPage> = Vec::new();
        for (page, result) in drawn {
            let name = &page.name;
            let (at, sheet, lists) = match result {
                Ok(done) => done,
                Err(error) => {
                    failed.push((page.name, drawing_message(&error)));
                    continue;
                }
            };
            let asked = inputs.get(page.plans.clone()).unwrap_or_default().iter();
            let asked = asked.filter_map(|(_, request, _)| request.permit);
            let asked = asked.map(|ask| ask.scale).fold(f64::INFINITY, f64::min);
            if sheet.scale > asked {
                notes.push(Message::new(
                    format!(
                        "{name}: drawn at 1:{}, because the paper has no room for 1:{asked}.",
                        sheet.scale
                    ),
                    format!(
                        "{name}: im Maßstab 1:{} gezeichnet, weil das Papier für 1:{asked} nicht reicht.",
                        sheet.scale
                    ),
                ));
            }
            if at > 0 && !for_permit {
                let word = ["A3", "A2", "A1"].get(at).copied().unwrap_or("A1");
                notes.push(Message::new(
                    format!("{name}: drawn on {word}, because A3 has no room for it at a useful scale."),
                    format!(
                        "{name}: auf {word} gezeichnet, weil A3 dafür in keinem brauchbaren Maßstab reicht."
                    ),
                ));
            }
            if !lists.is_empty() {
                notes.push(Message::new(
                    format!("{name}: the part list has no room beside the title block and follows whole on the next sheet."),
                    format!("{name}: Die Stückliste hat neben dem Schriftfeld keinen Platz und folgt ganz auf dem nächsten Blatt."),
                ));
            }
            pages.push(DrawnPage {
                page,
                paper: candidates.get(at).map_or(Paper::A3, |own| own.paper),
                sheet,
                lists,
            });
        }
        Ok(DrawnPlans {
            inputs,
            seen,
            pages,
            notes,
            said,
            failed,
        })
    }

    /// Draws plans, writes them and remembers what they were drawn from.
    pub(crate) fn print_plans(
        &mut self,
        requests: Vec<(String, Request)>,
        path: &std::path::Path,
        format: Format,
        print: Print,
    ) -> Result<Outcome, CommandError> {
        self.print_and_forget(requests, path, format, print, BTreeSet::new())
    }

    /// The same, and what was kept under the keys in `gone` is dropped.
    pub(crate) fn print_and_forget(
        &mut self,
        requests: Vec<(String, Request)>,
        path: &std::path::Path,
        format: Format,
        print: Print,
        mut gone: BTreeSet<String>,
    ) -> Result<Outcome, CommandError> {
        let language = print.language;
        let for_permit = requests.iter().any(|(_, own)| own.permit.is_some());
        let DrawnPlans {
            inputs,
            pages,
            mut notes,
            failed,
            ..
        } = self.draw_plans(requests, print, For::Print)?;
        notes.extend(failed.iter().map(said_undrawn));
        if pages.is_empty() {
            return Err(none_drawn(failed));
        }
        let word = match language {
            Language::German => "liste",
            Language::English => "list",
        };
        let mut labelled: Vec<(String, &Sheet)> = Vec::new();
        for (at, DrawnPage { sheet, lists, .. }) in (1..).zip(&pages) {
            labelled.push((at.to_string(), sheet));
            let lists = (1..).zip(lists);
            labelled.extend(lists.map(|(page, list)| (format!("{at}-{word}-{page}"), list)));
        }
        let files = write_sheets(path, format, &labelled)?;
        notes.extend(files_note(&files));
        notes.extend(block_note(
            pages.iter().map(|own| (&own.sheet, own.page.name.clone())),
        ));

        let mut listed = Vec::new();
        let mut recorded: BTreeMap<String, PrintedPlan> = BTreeMap::new();
        for own in &pages {
            let DrawnPage {
                page, sheet, lists, ..
            } = own;
            let name = &page.name;
            let own = inputs.get(page.plans.clone()).unwrap_or_default();
            let is_ground = own.iter().any(|(_, request, _)| request.ground.is_some());
            // Some of them by name, so that one knows what to look for.
            let [en, de] = [Language::English, Language::German]
                .map(|language| sheet.named_without_room(language))
                .map(|named| match named.as_str() {
                    // Not all that can be missing has a name.
                    "" => named,
                    _ => format!(" ({named})"),
                });
            if sheet.omitted > 0 && for_permit {
                let count = sheet.omitted;
                notes.push(Message::new(
                    format!(
                        "{}: {count} {} found no room{en}; a larger scale or smaller letters help.",
                        name,
                        plural(count, "dimension or word", "dimensions or words")
                    ),
                    format!(
                        "{}: {count} {} keinen Platz{de}; ein größerer Maßstab oder kleinere Schrift hilft.",
                        name,
                        plural(count, "Maß oder Wort fand", "Maße oder Wörter fanden")
                    ),
                ));
            // On a ground plan at the largest scale no other paper helps.
            } else if sheet.omitted > 0 && is_ground && sheet.scale <= USEFUL_GROUND {
                let count = sheet.omitted;
                notes.push(Message::new(
                    format!(
                        "{}: {count} {} found no room{en}. The command measure shows them in the drawing.",
                        name,
                        plural(count, "dimension", "dimensions")
                    ),
                    format!(
                        "{}: {count} {} keinen Platz{de}. Der Befehl „messen“ zeigt sie in der Zeichnung.",
                        name,
                        plural(count, "Maß fand", "Maße fanden")
                    ),
                ));
            } else if sheet.omitted > 0 {
                notes.push(Message::new(
                    format!(
                        "{}: {} {} found no room{en}; use a larger sheet or fewer views.",
                        name,
                        sheet.omitted,
                        plural(
                            sheet.omitted,
                            "dimension or number",
                            "dimensions or numbers"
                        )
                    ),
                    format!(
                        "{}: {} {} keinen Platz{de}; besser ein größeres Blatt oder weniger Ansichten nehmen.",
                        name,
                        sheet.omitted,
                        plural(
                            sheet.omitted,
                            "Maß oder Nummer fand",
                            "Maße oder Nummern fanden"
                        )
                    ),
                ));
            }
            let unlabelled = crate::drawings::said_unlabelled(sheet);
            notes.extend(
                self.said_placeless(sheet)
                    .into_iter()
                    .chain(unlabelled)
                    .map(|note| {
                        Message::new(
                            format!("{name}: {}", note.en),
                            format!("{name}: {}", note.de),
                        )
                    }),
            );
            for (key, request, input) in own {
                if let Ok(value) = serde_json::to_value(request) {
                    let is_permit = request.permit.is_some();
                    let paper = print.paper.filter(|_| is_permit).map(paper_key);
                    let orientation = orientation_key(print.orientation).filter(|_| is_permit);
                    let printed = PrintedPlan {
                        fingerprint: self
                            .history
                            .state()
                            .stamp(&input.fingerprint(), request.live),
                        request: value,
                        paper: paper.map(str::to_owned),
                        orientation: orientation.map(str::to_owned),
                    };
                    crate::exports::mark(crate::exports::Mark::Plan(key.clone(), printed.clone()));
                    recorded.insert(key.clone(), printed);
                }
            }
            let sum = |of: fn(&PlanInput) -> u32| -> u32 {
                own.iter().map(|(.., input)| of(input)).sum()
            };
            let mut plan = json!({
                "name": name,
                "number": page.number,
                "parts": sum(|input| input.count().0),
                "existing": sum(|input| input.count().1.existing),
                "demolished": sum(|input| input.count().1.demolished),
                "bought": sum(|input| input.count().1.bought),
                "views": own.iter().map(|(.., input)| input.views.len()).sum::<usize>(),
                "scale": sheet.scale,
                "omitted": sheet.omitted,
                "without_room": sheet.all_without_room(language),
                "fingerprint": sheet.fingerprint,
            });
            if let Some(plan) = plan.as_object_mut().filter(|_| !lists.is_empty()) {
                plan.insert("list_sheets".into(), json!(lists.len()));
            }
            listed.push(plan);
        }
        self.history.state().bind_prints(&mut recorded, &mut gone);
        // What was kept of an element while its sheet went by its assembly is replaced.
        let homes = self.history.state().elements_by_assembly().into_iter();
        let replaced = homes.filter(|(_, key)| recorded.contains_key(&element_plan(key)));
        let mut replaced: Vec<String> = replaced.map(|(id, _)| format!("assembly {id}")).collect();
        // Another set for the permit takes the place of the last one, which may have had other plans.
        replaced.extend(for_permit.then(|| "permit".to_owned()));
        let room = MOST_PLANS.saturating_sub(self.history.state().printed_plans.len());
        let mut outcome = Outcome::default();
        // A plan that is printed again just as it was kept changes nothing: no step, no mark.
        let is_new = !gone.is_empty()
            || recorded
                .iter()
                .any(|(key, plan)| self.history.state().printed_plans.get(key) != Some(plan));
        if is_new
            && (room >= recorded.len()
                || recorded
                    .keys()
                    .all(|k| self.history.state().printed_plans.contains_key(k)))
        {
            outcome = self.edit(
                Message::new("Print plans", "Pläne drucken"),
                None,
                move |doc, _| {
                    doc.printed_plans.retain(|key, _| {
                        let is_of = |old: &String| {
                            let side = key.strip_prefix(old.as_str());
                            side.is_some_and(|side| side.is_empty() || side.starts_with(' '))
                        };
                        !gone.contains(key) && !replaced.iter().any(is_of)
                    });
                    doc.printed_plans.extend(recorded);
                    Ok(())
                },
            )?;
            notes.push(Message::new(
                "The print is kept in the drawing, so that `sheetcheck` can say later whether the plan still fits; the drawing counts as changed.",
                "Der Druck ist in der Zeichnung vermerkt, damit „blattprüfung“ später sagen kann, ob der Plan noch stimmt; die Zeichnung gilt deshalb als geändert.",
            ));
        }
        outcome.value = json!({
            "files": files.iter().map(|f| f.to_string_lossy()).collect::<Vec<_>>(),
            "plans": listed,
        });
        crate::exports::missing_plans(&mut outcome, failed.into_iter().map(|(name, _)| name));
        outcome.notes.extend(notes);
        Ok(outcome)
    }
}

/// Whether it shows a house or a storey, which nobody builds from.
pub(crate) fn is_overview(request: &Request) -> bool {
    matches!(
        request.scope,
        Scope::All | Scope::Storey(_) | Scope::Level(_) | Scope::NoStorey
    )
}

/// The sheets with the whole part list that follow a plan without room for all its rows.
pub(crate) fn lists_behind(
    request: &Request,
    input: &PlanInput,
    sheet: &Sheet,
    settings: &SheetSettings,
) -> Result<Vec<Sheet>, DrawingError> {
    // Whoever builds by a sheet needs all its rows. An overview has its part list elsewhere.
    if sheet.unlisted == 0 || is_overview(request) {
        return Ok(Vec::new());
    }
    // The list lies as its plan does.
    let orientation = if sheet.size.y > sheet.size.x {
        Orientation::Upright
    } else {
        Orientation::Landscape
    };
    let settings = SheetSettings {
        orientation,
        ..settings.clone()
    };
    plan_lists(input, &settings)
}

/// Draws a plan on the first of the papers on which nothing is wrong with it, or else on the best one, and says which it
/// is.
pub(crate) fn on_the_best_paper(
    request: &Request,
    seen: &SeenPlan,
    candidates: &[SheetSettings],
) -> Result<(usize, Sheet), DrawingError> {
    // A ground plan is wanted larger, if there is paper for it, and so is a house that has no room on the
    // smallest paper. One that has stays there: a larger one would have to go to a copy shop.
    let is_ground = request.ground.is_some();
    let is_house = request.scope == Scope::All;
    let is_overview = is_overview(request);
    let useful: &[f64] = if is_ground || is_house {
        &[USEFUL_GROUND, USEFUL_SCALE]
    } else {
        &[USEFUL_SCALE]
    };
    let rank = |sheet: &Sheet| {
        let met = useful.iter().position(|scale| sheet.scale <= *scale);
        met.unwrap_or(useful.len())
    };
    // What is wrong with a sheet, the worst first: rows of the list and dimensions that are missing, a scale
    // that is too small, and values that have to stand off their lines because of the scale. The thin walls
    // of a ground plan always have such values, and an overview is not what one builds from.
    let cost = |sheet: &Sheet| {
        let is_free = is_ground || is_overview;
        let squeezed = if is_free { 0 } else { sheet.squeezed };
        (sheet.unlisted, sheet.omitted, rank(sheet), squeezed)
    };
    // The first paper on which nothing is wrong; failing that, the best one, of equal ones the smallest. If
    // dimensions are missing on every paper, the largest at least shows the rest well; but a ground plan
    // does not get larger on it.
    let mut best: Result<(usize, Sheet), _> = Err(DrawingError::BadPlan("paper"));
    for (at, settings) in candidates.iter().enumerate() {
        match seen.on(settings) {
            Ok(sheet) => {
                let has_all = sheet.unlisted == 0 && sheet.omitted == 0;
                let stays = is_house && at == 0 && has_all && sheet.scale <= USEFUL_SCALE;
                let is_done = stays || cost(&sheet) == (0, 0, 0, 0);
                let is_better = best.as_ref().map_or(true, |(_, best)| {
                    let both_lack = best.omitted > 0 && sheet.omitted > 0;
                    cost(&sheet) < cost(best) || both_lack && !is_ground
                });
                if is_better {
                    best = Ok((at, sheet));
                }
                if is_done {
                    break;
                }
            }
            Err(error) if best.is_err() => best = Err(error),
            Err(_) => {}
        }
    }
    best
}

/// A plan to draw: its key in the document, its name, its number and what is on it.
pub(super) type Item = (String, String, String, Scope);

/// A plan with the place of its paper among the candidates and the sheets with its part list.
type Drawn = Result<(usize, Sheet, Vec<Sheet>), DrawingError>;

/// The plans on one sheet, by their places among all, and what the sheet is called.
pub(crate) struct PageOf {
    pub plans: Range<usize>,
    pub name: String,
    number: String,
}

type Page = (PageOf, Drawn);

/// Every plan on a sheet of its own.
fn own_pages(inputs: &[(String, Request, PlanInput)], drawn: Vec<Drawn>) -> Vec<Page> {
    let pages = inputs.iter().enumerate().zip(drawn);
    let pages = pages.map(|((at, (_, request, _)), drawn)| {
        let page = PageOf {
            plans: at..at + 1,
            name: request.name.clone(),
            number: request.number.clone(),
        };
        (page, drawn)
    });
    pages.collect()
}

/// Draws plans that belong together on sheets of one size: the first one on which each has the scale it is wanted at and
/// nothing is left out, else the one on which least is wrong.
fn drawn_alike(
    inputs: &[(String, Request, PlanInput)],
    candidates: &[SheetSettings],
    language: Language,
) -> Vec<Drawn> {
    on_the_first_paper(&seen_of(inputs, language), candidates)
}

type Seen = Result<SeenPlan, DrawingError>;

fn seen_of(inputs: &[(String, Request, PlanInput)], language: Language) -> Vec<Seen> {
    let own: Vec<&PlanInput> = inputs.iter().map(|(_, _, input)| input).collect();
    // A copy without the bodies, which are shared: the inputs get their numbers afterwards.
    parallel(&own, |input| {
        SeenPlan::new(Arc::new(PlanInput::clone(input)), language)
    })
}

fn on_the_first_paper(seen: &[Seen], candidates: &[SheetSettings]) -> Vec<Drawn> {
    let mut best: Option<((usize, usize, usize), Vec<Drawn>)> = None;
    for (at, settings) in candidates.iter().enumerate() {
        let drawn = parallel(seen, |seen| {
            let seen = seen.as_ref().map_err(Clone::clone)?;
            Ok((at, seen.on(settings)?, Vec::new()))
        });
        let wanted = seen.iter().map(|own| own.as_ref().ok()?.largest_scale());
        let sheets = || drawn.iter().map(|own| own.as_ref().ok().map(|own| &own.1));
        let is_small = |(sheet, wanted): &(Option<&Sheet>, Option<f64>)| {
            sheet.is_some_and(|sheet| wanted.is_some_and(|wanted| sheet.scale > wanted))
        };
        let cost = (
            sheets().filter(Option::is_none).count(),
            sheets().zip(wanted).filter(is_small).count(),
            sheets().flatten().map(|sheet| sheet.omitted).sum(),
        );
        if best.as_ref().is_none_or(|(least, _)| cost < *least) {
            best = Some((cost, drawn));
        }
        if cost == (0, 0, 0) {
            break;
        }
    }
    best.map(|(_, drawn)| drawn).unwrap_or_default()
}

/// Draws the plans of a permit. One that cannot be drawn goes out, by its name and the reason, and the others are numbered
/// without it, unless none is left.
fn drawn_together(
    inputs: &mut Vec<(String, Request, PlanInput)>,
    candidates: &[SheetSettings],
    language: Language,
) -> (Vec<Page>, Vec<(String, Message)>) {
    let mut out = Vec::new();
    loop {
        number_all(inputs);
        let drawn = drawn_alike(inputs, candidates, language);
        let failed = drawn.iter().filter(|own| own.is_err()).count();
        if failed == 0 || failed == drawn.len() {
            return (own_pages(inputs, drawn), out);
        }
        let mut drawn = drawn.into_iter();
        inputs.retain(|(_, request, _)| match drawn.next() {
            Some(Err(error)) => {
                out.push((request.name.clone(), drawing_message(&error)));
                false
            }
            _ => true,
        });
    }
}

/// Draws the plans of a permit on sheets that several share. One that cannot be drawn goes out here as well. What is seen
/// of the others goes to `kept`. They get no numbers.
fn drawn_shared(
    inputs: &mut Vec<(String, Request, PlanInput)>,
    (candidates, language): (&[SheetSettings], Language),
    (asked, division): (Vec<Option<PermitAsk>>, &Division),
    kept: &mut Vec<SeenPlan>,
) -> (Vec<Page>, Vec<(String, Message)>) {
    let mut out = Vec::new();
    loop {
        let seen = seen_of(inputs, language);
        let drawn = on_the_first_paper(&seen, candidates);
        let failed: Vec<Option<Message>> = drawn
            .iter()
            .map(|own| own.as_ref().err().map(drawing_message))
            .collect();
        let count = failed.iter().flatten().count();
        if count == drawn.len() {
            return (own_pages(inputs, drawn), out);
        }
        if count == 0 {
            let pages = if matches!(division, Division::Single) {
                own_pages(inputs, drawn)
            } else {
                shared_pages(inputs, (&asked, division), &seen, &drawn, candidates)
            };
            kept.extend(seen.into_iter().flatten());
            return (pages, out);
        }
        let mut failed = failed.into_iter();
        inputs.retain(|(_, request, _)| match failed.next().flatten() {
            Some(why) => {
                out.push((request.name.clone(), why));
                false
            }
            None => true,
        });
    }
}

/// Puts plans that are drawn one by one together: as many neighbours of one kind on a sheet as have room there at their
/// scale, without losing anything that each shows on a sheet of its own.
fn shared_pages(
    inputs: &[(String, Request, PlanInput)],
    (asked, division): (&[Option<PermitAsk>], &Division),
    seen: &[Seen],
    drawn: &[Drawn],
    candidates: &[SheetSettings],
) -> Vec<Page> {
    let single: Vec<(usize, &Sheet)> = drawn
        .iter()
        .flatten()
        .map(|(at, sheet, _)| (*at, sheet))
        .collect();
    let plans: Vec<&SeenPlan> = seen.iter().flatten().collect();
    let asks: Vec<Option<PermitAsk>> = inputs.iter().map(|(_, own, _)| own.permit).collect();
    // All single ones are on the same paper.
    let paper = single.first().and_then(|(at, _)| candidates.get(*at));
    let on_one =
        |own: Range<usize>, head: &SheetHead, lies: Option<Orientation>| -> Option<Sheet> {
            let (plans, single) = (plans.get(own.clone())?, single.get(own)?);
            // None of them gets smaller than it is alone.
            let largest = single.iter().map(|(_, own)| own.scale);
            let largest = largest.fold(f64::INFINITY, f64::min);
            let omitted: usize = single.iter().map(|(_, own)| own.omitted).sum();
            let paper = paper?;
            let ways: &[Orientation] = match paper.orientation {
                Orientation::Auto => &[Orientation::Landscape, Orientation::Upright],
                Orientation::Landscape => &[Orientation::Landscape],
                Orientation::Upright => &[Orientation::Upright],
            };
            let mut ways = ways
                .iter()
                .filter(|own| lies.is_none_or(|lies| lies == **own));
            ways.find_map(|orientation| {
                let settings = SheetSettings {
                    orientation: *orientation,
                    ..paper.clone()
                };
                let sheet = shared_sheet(plans, head, &settings).ok()?;
                (sheet.scale <= largest && sheet.omitted <= omitted).then_some(sheet)
            })
        };
    let head = |own: Range<usize>, page: [usize; 2]| {
        let name = name_together(inputs.get(own).unwrap_or_default(), asked);
        SheetHead {
            number: number_of(page),
            permit: Some(PermitSheet {
                content: name.clone(),
                number: String::new(),
                page: Some(page),
            }),
            name,
        }
    };
    // With how the sheet has to lie, if that is settled.
    let mut groups: Vec<(Range<usize>, Option<Orientation>)> = Vec::new();
    if let Division::Known(sizes) = division {
        let mut from = 0;
        for size in sizes {
            groups.push((from..from + size, None));
            from += size;
        }
        // The house may have changed since the sheets were divided so.
        let fits = |(own, _): &(Range<usize>, _)| {
            own.len() == 1 || on_one(own.clone(), &head(own.clone(), [1, 1]), None).is_some()
        };
        if from != inputs.len() || !groups.iter().all(fits) {
            groups.clear();
        }
    }
    let mut from = groups.last().map_or(0, |(own, _)| own.end);
    while let Some(first) = asks.get(from) {
        let alike = asks.iter().skip(from).take_while(|ask| {
            let both = ask.zip(*first);
            both.is_some_and(|(ask, first)| ask.is_like(&first))
        });
        let most = alike.count().clamp(1, MAX_VIEWS);
        let sizes = (2..=most).rev();
        let mut sizes = sizes.map(|count| from..from + count);
        let all = [1, inputs.len()];
        let fits = |own: &Range<usize>, lies| {
            let head = head(own.clone(), all);
            on_one(own.clone(), &head, lies).is_some()
        };
        let own = sizes.find(|own| fits(own, None));
        let own = own.unwrap_or(from..from + 1);
        // Four elevations stand better two and two on sheets that lie the same way than three and one.
        if most == 4 && own.len() == 3 && first.is_some_and(|ask| ask.is_elevation()) {
            let pairs = [from..from + 2, from + 2..from + 4];
            let mut ways = [Orientation::Landscape, Orientation::Upright].into_iter();
            let lies = ways.find(|lies| pairs.iter().all(|own| fits(own, Some(*lies))));
            if lies.is_some() {
                groups.extend(pairs.map(|own| (own, lies)));
                from += 4;
                continue;
            }
        }
        from = own.end;
        groups.push((own, None));
    }
    let count = groups.len();
    let pages = (1..).zip(groups).map(|(at, (plans, lies))| {
        let head = head(plans.clone(), [at, count]);
        let place = single.get(plans.start).map_or(0, |(at, _)| *at);
        let sheet = if plans.len() > 1 {
            on_one(plans.clone(), &head, lies).ok_or(DrawingError::DoesNotFit)
        } else {
            let own = seen.get(plans.start).and_then(|own| own.as_ref().ok());
            let own = own.zip(paper).ok_or(DrawingError::BadPlan("views"));
            own.and_then(|(own, paper)| shared_sheet(&[own], &head, paper))
        };
        let page = PageOf {
            plans,
            name: head.name,
            number: head.number,
        };
        (page, sheet.map(|sheet| (place, sheet, Vec::new())))
    });
    pages.collect()
}

#[cfg(test)]
mod tests {
    use frato_drawing::{Direction, PlanView};
    use frato_geom::{DVec2, DVec3};

    use super::*;
    use crate::ground_plan::GroundAsk;

    /// Of three plans the second one shows nothing.
    #[test]
    fn a_plan_that_cannot_be_drawn_is_not_counted() {
        let plan = |name: &str, size: f64| {
            let corners = [DVec2::ZERO, DVec2::X, DVec2::ONE, DVec2::Y];
            let ring = corners.map(|at| (at * size).extend(0.0)).to_vec();
            let view = PlanView {
                closed: Some(if size > 0.0 { vec![ring] } else { Vec::new() }),
                numbers: false,
                ..PlanView::section(Direction::Top, DVec3::ZERO, None).unwrap()
            };
            let input = PlanInput {
                views: vec![view],
                without_list: true,
                ..PlanInput::default()
            };
            let (scope, ask) = (
                Scope::All,
                GroundAsk {
                    stage: crate::building::Stage::Change,
                    cut: 1000.0,
                    beams: false,
                    closed: true,
                    metres: false,
                },
            );
            let request = Request::ground(name.to_owned(), String::new(), scope, true, ask);
            (name.to_owned(), request, input)
        };
        for is_shared in [false, true] {
            let mut plans = vec![plan("a", 5000.0), plan("b", 0.0), plan("c", 5000.0)];
            let paper = [SheetSettings::default()];
            let german = Language::German;
            let (drawn, out) = if is_shared {
                let how = (vec![None; 3], &Division::Fitting);
                let (drawn, out) = drawn_shared(&mut plans, (&paper, german), how, &mut Vec::new());
                let sheets = drawn.iter().map(|(page, _)| page.plans.clone());
                number_sheets(&mut plans, &sheets.collect::<Vec<_>>());
                (drawn, out)
            } else {
                drawn_together(&mut plans, &paper, german)
            };
            assert!(drawn.len() == 2 && drawn.iter().all(|(_, sheet)| sheet.is_ok()));
            assert_eq!(out.first().map(|(name, _)| name.as_str()), Some("b"));
            let numbers = plans.iter().map(|(_, _, input)| input.number.as_str());
            assert_eq!(numbers.collect::<Vec<_>>(), ["1 / 2", "2 / 2"]);
        }
    }
}
