//! `drawing.measure` adds chains to ground plans, elevations and upright sections in one go. What it puts there is
//! what somebody could have clicked: nothing of it is measured anew by itself, and each chain can be moved, changed and
//! taken off like any other. The behaviour is in `docs/specs/drawings.md`, "Measured in one go".

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{CommandError, Message, Outcome};
use frato_drawing::{LineFrom, OwnShows, OwnWay, SheetView, Thing, ThingKind, ValueText};
use frato_geom::DVec2;
use serde_json::json;

use super::anchor::Anchor;
use super::commands::scale_words;
use super::own::{Dimension, Kind, Own, Point, id_in, own_key};
use super::own_commands::{full, small};
use super::picture::Page;
use super::places::smaller_scales;
use super::stored::{Drawing, Placed};
use super::views::{named_view, need_shown};
use super::words::{next_paper, written};
use crate::commands::refused;
use crate::params::{Args, bad};
use crate::session::Session;
use crate::sheets::paper_key;
use crate::tied::MAX_POINTS;

mod ground;
mod places;

use places::{Facade, SAME, has};

/// From the picture of the view to the first line and from there to the next one, on the paper. Where that has no room
/// they stand closer.
const LINES: [(f64, f64); 2] = [(9.0, 8.0), (6.5, 6.0)];
/// The numbers stand so far over their line, and a stroke goes so far under it.
const OVER: f64 = 5.0;
const UNDER: f64 = 1.2;
/// A line that would lie on something else goes on in such steps.
const STEP: f64 = 1.0;
/// What is on the sheet keeps so much away from its frame.
const INSIDE: f64 = 1.0;
/// Without a frame nothing comes closer to the edge of the paper.
const PAPER_EDGE: f64 = 10.0;
/// So many larger sheets and smaller scales are tried to say what helps.
const TRIES: usize = 2;

/// A place that a chain is to have.
#[derive(Debug, Clone)]
struct Stop {
    /// Up or to the right, in mm of the building.
    at: f64,
    place: Anchor,
}

/// A chain that a view is to have.
#[derive(Clone)]
struct Wanted {
    is_up: bool,
    /// Where there is no room for all, those with the highest number go first.
    rank: usize,
    what: Message,
    /// From below or from the left, each place once.
    stops: Vec<Stop>,
}

impl Wanted {
    /// None if there is nothing to measure.
    fn new(is_up: bool, rank: usize, what: Message, mut stops: Vec<Stop>) -> Option<Self> {
        stops.sort_by(|a, b| a.at.total_cmp(&b.at));
        stops.dedup_by(|next, kept| next.at - kept.at < SAME);
        (stops.len() > 1).then_some(Self {
            is_up,
            rank,
            what,
            stops,
        })
    }

    fn places(&self) -> Vec<f64> {
        self.stops.iter().map(|own| own.at).collect()
    }
}

/// A chain that somebody or this command put into the view before.
struct There {
    id: u64,
    is_up: bool,
    /// The numbers of its points and where they are now.
    points: Vec<(usize, f64)>,
    /// A number is missing, so a place was taken out of it.
    has_gap: bool,
    stored: usize,
    can_split: bool,
    is_overall: bool,
}

impl There {
    fn places(&self) -> Vec<f64> {
        self.points.iter().map(|own| own.1).collect()
    }

    fn reach(&self) -> (f64, f64) {
        let all = self.points.iter().map(|own| own.1);
        all.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        })
    }

    fn shared_with(&self, wanted: &Wanted) -> usize {
        let own = self.places();
        let all = wanted.places().into_iter();
        all.filter(|at| has(&own, *at)).count()
    }

    fn covers(&self, wanted: &Wanted) -> bool {
        if self.is_up != wanted.is_up {
            return false;
        }
        if wanted.stops.len() == 2 {
            let (low, high) = self.reach();
            let places = wanted.places();
            return (self.is_overall || self.points.len() == 2)
                && has(&places, low)
                && has(&places, high)
                && high - low >= SAME;
        }
        !self.is_overall
            && self.shared_with(wanted) == wanted.stops.len()
            && (wanted.is_up || wanted.stops.windows(2).all(|pair| self.has_span(pair)))
    }

    fn has_span(&self, pair: &[Stop]) -> bool {
        let [a, b] = pair else {
            return false;
        };
        let places = self.places();
        has(&places, a.at)
            && has(&places, b.at)
            && !places
                .iter()
                .any(|at| *at >= a.at + SAME && *at <= b.at - SAME)
    }

    fn is_beyond(&self, at: f64) -> bool {
        let (low, high) = self.reach();
        at < low - SAME || at > high + SAME
    }
}

type Continuation = (u64, Vec<(usize, f64)>, Vec<Stop>);

/// What becomes of a view.
#[derive(Default)]
struct Change {
    name: String,
    new: Vec<(Wanted, f64)>,
    /// Places for chains that are there already.
    more: Vec<(u64, Vec<Stop>)>,
    /// Chains that lack places that somebody may have taken out, and how many.
    unsure: Vec<(u64, usize)>,
    no_room: Vec<Wanted>,
    full: Vec<usize>,
    splits: Vec<Continuation>,
    /// Heights of openings that are in no chain.
    heights_left: usize,
    missing_marks: Vec<String>,
    askew: Vec<String>,
    roof_windows: usize,
    /// There is nothing in the view that gives a place.
    is_empty: bool,
    selected: bool,
    notes: Vec<Message>,
    square_ground: bool,
}

/// The chains that a view has already.
fn there(
    drawing: &Drawing,
    view: &str,
    facade: &Facade<'_>,
    page: &Page,
    session: &Session,
) -> Vec<There> {
    let scene = page.seen.scene(view, session.seen_model());
    let own = drawing.own.iter().filter(|own| own.view == view);
    let all = own.filter_map(|own| {
        let Kind::Dimension(chain) = &own.kind else {
            return None;
        };
        let is_up = match chain.way {
            OwnWay::Level => false,
            OwnWay::Upright => true,
            OwnWay::Straight | OwnWay::Square => return None,
        };
        let points = chain.points_now(scene).ok()?.into_iter();
        let points = points.map(|(point, at)| (point.number, facade.along(at, is_up)));
        let highest = chain.points.iter().map(|own| own.number).max();
        Some(There {
            id: own.id,
            is_up,
            points: points.collect(),
            has_gap: highest.is_some_and(|highest| highest > chain.points.len()),
            stored: chain.points.len(),
            can_split: own.group.is_none()
                && own.hold.is_none()
                && !drawing.changes.keys().any(|key| id_in(key) == Some(own.id)),
            is_overall: chain.overall,
        })
    });
    let mut all: Vec<There> = all.collect();
    // Of two chains with the same places the whole one counts first.
    all.sort_by_key(|own| own.has_gap);
    all
}

/// Whether a box of the paper lies on another one.
fn is_on([low, high]: [DVec2; 2], [from, to]: [DVec2; 2]) -> bool {
    low.cmplt(to).all() && high.cmpgt(from).all()
}

fn limits(page: &Page) -> (DVec2, DVec2) {
    let sheet = &page.sheet;
    let frame = sheet.things.iter().find(|own| own.kind == ThingKind::Frame);
    frame.map_or(
        (
            DVec2::splat(PAPER_EDGE),
            sheet.size - DVec2::splat(PAPER_EDGE),
        ),
        |own| {
            (
                // The strip with the title block goes over the whole width of the sheet.
                own.low + DVec2::new(INSIDE, sheet.foot.max(INSIDE)),
                own.high - DVec2::splat(INSIDE),
            )
        },
    )
}

/// Looks for the lines of new chains at the left of a view or below it, from the inside outwards: how far each is from the
/// picture. None if they do not all have room.
fn lines_for(
    page: &Page,
    view: &SheetView,
    facade: &Facade<'_>,
    new: &[&Wanted],
) -> Option<Vec<f64>> {
    let sheet = &page.sheet;
    let (low, high) = limits(page);
    let inside = format!("{}/", view.key);
    let is_mine = |thing: &Thing| {
        if thing.key.starts_with(&inside) {
            return true;
        }
        let own = id_in(&thing.key);
        let own = own.and_then(|id| page.drawing.own.iter().find(|own| own.id == id));
        own.is_some_and(|own| own.view == view.key || own.view.is_empty())
    };
    let is_solid = |thing: &&Thing| {
        use ThingKind::{Frame, Ground, Lines, Part, View};
        !thing.is_hidden && !matches!(thing.kind, Frame | Ground | Lines | Part | View)
    };
    // A line goes past what belongs to its own view, and never past anything else.
    let things = || sheet.things.iter().filter(is_solid);
    let mine: Vec<[DVec2; 2]> = things()
        .filter(|own| is_mine(own))
        .map(|own| [own.low, own.high])
        .collect();
    let views = sheet.views.iter().filter(|own| own.key != view.key);
    let mut others: Vec<[DVec2; 2]> = views.map(|own| [own.low, own.high]).collect();
    others.extend(
        things()
            .filter(|own| !is_mine(own))
            .map(|own| [own.low, own.high]),
    );
    LINES.into_iter().find_map(|(first, apart)| {
        let mut off = first;
        let mut found = Vec::new();
        for wanted in new {
            let [from, to] = facade.on_paper(&wanted.places(), wanted.is_up);
            loop {
                let around = if wanted.is_up {
                    let line = view.low.x - off;
                    [DVec2::new(line - OVER, from), DVec2::new(line + UNDER, to)]
                } else {
                    let line = view.low.y - off;
                    [DVec2::new(from, line - UNDER), DVec2::new(to, line + OVER)]
                };
                let is_inside = around[0].cmpge(low).all() && around[1].cmple(high).all();
                if !is_inside || others.iter().any(|own| is_on(around, *own)) {
                    return None;
                }
                if !mine.iter().any(|own| is_on(around, *own)) {
                    break;
                }
                off += STEP;
            }
            found.push(off);
            off += apart;
        }
        Some(found)
    })
}

/// The lines for as many of the chains as have room, and those that have none.
fn placed(
    page: &Page,
    view: &SheetView,
    facade: &Facade<'_>,
    mut new: Vec<Wanted>,
) -> (Vec<(Wanted, f64)>, Vec<Wanted>) {
    let mut left = Vec::new();
    while !new.is_empty() {
        let all: Vec<&Wanted> = new.iter().collect();
        if let Some(lines) = lines_for(page, view, facade, &all) {
            return (new.into_iter().zip(lines).collect(), left);
        }
        let ranks = new.iter().enumerate().map(|(at, own)| (own.rank, at));
        if let Some((_, last)) = ranks.max() {
            left.push(new.remove(last));
        }
    }
    (Vec::new(), left)
}

/// Continue on the same line. Keep even the sleeping anchors on the first half, share just the turning
/// point and keep the original anchors on both halves. Never renumber spans with individual edits.
fn continue_line(
    next: &mut Drawing,
    id: u64,
    live: &[(usize, f64)],
    more: &[Stop],
) -> Result<u64, CommandError> {
    let own = next.own_mut(id).ok_or_else(full)?;
    let Kind::Dimension(chain) = &mut own.kind else {
        return Err(full());
    };
    let mut visible = Vec::new();
    chain.points.retain(|point| {
        if let Some((_, at)) = live.iter().find(|(n, _)| *n == point.number) {
            visible.push(Stop {
                at: *at,
                place: point.place.clone(),
            });
            false
        } else {
            true
        }
    });
    visible.extend_from_slice(more);
    visible.sort_by(|a, b| a.at.total_cmp(&b.at));
    let cut = visible.len() / 2;
    let points = |stops: &[Stop]| {
        (1..)
            .zip(stops)
            .map(|(number, stop)| Point {
                number,
                place: stop.place.clone(),
            })
            .collect::<Vec<_>>()
    };
    let (left, right) = visible.split_at(cut);
    let mut tail = chain.clone();
    tail.points = points(right);
    chain.points.extend(points(left));
    chain.points.extend(tail.points.first().cloned());
    for (number, point) in (1..).zip(&mut chain.points) {
        point.number = number;
    }
    let view = own.view.clone();
    next.put_own(&view, Kind::Dimension(tail)).ok_or_else(full)
}

/// Gives a chain more places. The numbers have no gap afterwards, and its upper or right end has the highest one, so that
/// a gap always means that somebody took a place out.
fn add_places(next: &mut Drawing, id: u64, stops: Vec<Stop>, (last, high): (usize, f64)) {
    let Some(Own {
        kind: Kind::Dimension(own),
        ..
    }) = next.own_mut(id)
    else {
        return;
    };
    let highest = own.points.iter().map(|own| own.number).max();
    let end = highest.unwrap_or_default() + stops.len();
    if stops.last().is_some_and(|stop| stop.at > high + SAME) {
        own.points.extend(
            (highest.unwrap_or_default() + 1..)
                .zip(stops)
                .map(|(number, stop)| Point {
                    number,
                    place: stop.place,
                }),
        );
        return;
    }
    let numbers = std::iter::once(last).chain(highest.unwrap_or_default() + 1..);
    if let Some(point) = own.points.iter_mut().find(|own| own.number == last) {
        point.number = end;
    }
    let new = stops.into_iter().zip(numbers);
    own.points.extend(new.map(|(stop, number)| Point {
        number,
        place: stop.place,
    }));
    // What was changed beside the end goes along with its number.
    let keys: Vec<String> = next.changes.keys().cloned().collect();
    for key in keys.into_iter().filter(|key| id_in(key) == Some(id)) {
        let pieces = key.split('/').enumerate().map(|(at, piece)| {
            if at > 1 && piece == last.to_string() {
                end.to_string()
            } else {
                piece.to_owned()
            }
        });
        let new = pieces.collect::<Vec<_>>().join("/");
        if new != key
            && let Some(change) = next.changes.remove(&key)
        {
            next.changes.insert(new, change);
        }
    }
}

fn dimension(wanted: Wanted, off: f64) -> Dimension {
    let points = (1..).zip(wanted.stops);
    Dimension {
        points: points
            .map(|(number, stop)| Point {
                number,
                place: stop.place,
            })
            .collect(),
        edge: None,
        way: if wanted.is_up {
            OwnWay::Upright
        } else {
            OwnWay::Level
        },
        from: LineFrom::Low,
        off: small(-off),
        shows: OwnShows::default(),
        overall: false,
        text: ValueText::default(),
    }
}

impl Session {
    fn seen_model(&self) -> &frato_timber::Model {
        &self.history.state().model
    }

    pub(super) fn drawing_measure(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        if old.part_shown().is_some() {
            return Err(refused(
                "The sheet of a single part has its dimensions already. This command is for ground plans, elevations and sections of a building.",
                "Das Blatt eines einzelnen Teils hat seine Maße schon. Dieser Befehl ist für Grundrisse, Ansichten und Schnitte eines Gebäudes.",
            ));
        }
        let page = self.page_now(&old)?;
        let views = Self::sides_of(&page, args)?;
        let kinds = match args.choice("what") {
            Some("heights") => [true, false],
            Some("widths") => [false, true],
            _ => [true, true],
        };
        let mut next = self.to_put_on(&old);
        let mut current = page.clone();
        let mut ids = Vec::new();
        let mut changes = Vec::new();
        for view in &views {
            if ground::is_ground(view) {
                if kinds[1] {
                    changes.push(self.measure_ground(&mut current, view, &mut next, &mut ids)?);
                }
                continue;
            }
            let mut change = self.chains_for(&current, view, kinds);
            let before = ids.len();
            for (id, live, more) in &change.splits {
                ids.push(*id);
                ids.push(continue_line(&mut next, *id, live, more)?);
            }
            let more = change.more.iter().map(|(id, stops)| (*id, stops.clone()));
            for (id, stops) in more {
                let end = self.end_of(&page, view, &old, id).ok_or_else(full)?;
                add_places(&mut next, id, stops, end);
                ids.push(id);
            }
            // Render before measuring the next view. It must see the same occupied places as
            // in a separate call, including numbers displaced from a crowded line.
            loop {
                let mut trial = next.clone();
                let mut new_ids = Vec::new();
                for (wanted, off) in &change.new {
                    let kind = Kind::Dimension(dimension(wanted.clone(), *off));
                    new_ids.push(trial.put_own(&view.key, kind).ok_or_else(full)?);
                }
                if new_ids.is_empty() && before == ids.len() {
                    break;
                }
                let placed = self.page_now(&Arc::new(trial.clone()))?;
                let sheet = &placed.sheet;
                let frame = sheet.things.iter().find(|own| own.kind == ThingKind::Frame);
                let bottom = frame.map_or(PAPER_EDGE, |own| own.low.y + sheet.foot.max(INSIDE));
                let below = sheet.texts.iter().filter(|text| text.bounds().0.y < bottom);
                let mut crossing = below.filter_map(|text| {
                    let thing = sheet.things.get(usize::try_from(text.thing?).ok()?)?;
                    let id = id_in(&thing.key)?;
                    new_ids.iter().position(|own| *own == id)
                });
                if let Some(at) = crossing.next() {
                    let (wanted, _) = change.new.remove(at);
                    change.no_room.push(wanted);
                    continue;
                }
                next = trial;
                current = placed;
                ids.extend(new_ids);
                break;
            }
            changes.push(change);
        }
        if changes.is_empty() {
            return Err(refused(
                "A ground plan has no heights. Choose widths to measure along walls that stand askew.",
                "Im Grundriss gibt es keine Höhen. Wähle Breiten für die Maße entlang schräger Wände.",
            ));
        }
        if changes
            .iter()
            .all(|own| own.square_ground && own.notes.is_empty())
        {
            return Err(refused(
                "Every wall has its chain already. No wall stands askew to the others.",
                "Jede Wand hat schon ihre Maßkette. Keine steht schräg zu den anderen.",
            ));
        }
        let only_selected = changes.iter().all(|own| own.selected || own.square_ground);
        let no_room = changes.iter().any(|own| !own.no_room.is_empty());
        let mut said: Vec<_> = changes
            .iter()
            .flat_map(|change| said_of(change, &old, &page))
            .collect();
        if no_room && views.iter().any(|view| !ground::is_ground(view)) {
            said.extend(self.what_helps(&old, args, kinds));
        }
        if ids.is_empty() {
            let is_told = !said.is_empty();
            let there = views.iter().any(|view| {
                let mut own = old.own.iter();
                own.any(|own| own.view == view.key && matches!(own.kind, Kind::Dimension(_)))
            });
            if only_selected || no_room || (is_told && !there) {
                let (en, de): (Vec<String>, Vec<String>) =
                    said.into_iter().map(|own| (own.en, own.de)).unzip();
                return Err(refused(en.join(" "), de.join(" ")));
            }
            if !is_told && page.sheet.omitted > page.sheet.unplaced.len() {
                said.extend(page.drawn.notices.iter().cloned());
            }
            if said.is_empty() {
                said.push(Message::new(
                    "All dimensions are there already. Nothing was changed.",
                    "Alle Maße sind schon da. Es wurde nichts geändert.",
                ));
            }
            return Ok(Outcome {
                value: json!({ "drawing": old.id, "things": [] }),
                notes: said,
                ..Outcome::default()
            });
        }
        let label = Message::new("Dimension a view", "Ansicht bemaßen");
        let mut outcome = self.put_drawing(label, &old, next)?;
        let keys: Vec<String> = ids.iter().map(|id| own_key(*id)).collect();
        let now = self.drawing_of(args)?;
        let sheet = self.page_now(&now)?.sheet;
        for own in now.own.iter().filter(|own| ids.contains(&own.id)) {
            if let Some(view) = sheet.views.iter().find(|v| v.key == own.view) {
                said.extend(super::own_commands::grid_holds(
                    self.history.state(),
                    view,
                    own,
                ));
            }
        }
        let texts: Vec<Vec<String>> = keys.iter().map(|key| written(&sheet, key)).collect();
        said.append(&mut outcome.notes);
        outcome.notes = said;
        if let Some(value) = outcome.value.as_object_mut() {
            value.insert("things".to_owned(), json!(keys));
            value.insert("texts".to_owned(), json!(texts));
        }
        Ok(outcome)
    }

    /// The named view or all ground plans, elevations and sections, without details.
    fn sides_of(page: &Page, args: &Args) -> Result<Vec<SheetView>, CommandError> {
        let is_side = |view: &SheetView| view.up.z > 1.0 - 1e-6 || ground::is_ground(view);
        if let Some(name) = args.text("view") {
            let view = need_shown(page, &named_view(page, name)?)?;
            return if is_side(&view) {
                Ok(vec![view])
            } else {
                Err(bad(
                    "view",
                    "choose a ground plan, an elevation or an upright section",
                    "Wähle einen Grundriss, eine Ansicht von der Seite oder einen senkrechten Schnitt",
                ))
            };
        }
        let views = page.sheet.views.iter().filter(|view| {
            let placed = page.drawing.view(&view.key);
            is_side(view) && !placed.is_some_and(Placed::is_detail)
        });
        let views: Vec<SheetView> = views.cloned().collect();
        if views.is_empty() {
            return Err(refused(
                "There is no ground plan, elevation or upright section on this plan.",
                "Auf diesem Plan ist kein Grundriss, keine Ansicht von der Seite und kein senkrechter Schnitt.",
            ));
        }
        Ok(views)
    }

    /// The number of the uppermost point of a chain, or of the one farthest to the right.
    fn end_of(
        &self,
        page: &Page,
        view: &SheetView,
        old: &Drawing,
        id: u64,
    ) -> Option<(usize, f64)> {
        let scene = page.seen.scene(&view.key, self.seen_model());
        let facade = Facade::of(self, view, scene)?;
        let all = there(old, &view.key, &facade, page, self);
        let own = all.into_iter().find(|own| own.id == id)?;
        own.points.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// What a view gets.
    fn chains_for(&self, page: &Page, view: &SheetView, [heights, widths]: [bool; 2]) -> Change {
        let mut change = Change {
            name: view.name.clone(),
            ..Change::default()
        };
        let scene = page.seen.scene(&view.key, self.seen_model());
        let source = super::stored::source_of(&view.key).0;
        let extra = page.drawing.request_from(source, self.seen_model());
        let request = extra.as_ref().unwrap_or(&page.request);
        // Both "only" and "hide" store the excluded ids. A few hidden parts leave the building;
        // a view reduced to a minority of the parts is treated as a selection.
        let parts = scene.plan.input().parts.iter().filter(|part| part.id != 0);
        let reduced = page.drawing.view(&view.key).is_some_and(|placed| {
            let (hidden, shown) = parts.fold((0, 0), |(hidden, shown), part| {
                if placed.show.without.contains(&part.id) {
                    (hidden + 1, shown)
                } else {
                    (hidden, shown + 1)
                }
            });
            hidden > shown
        });
        if reduced
            || (request.permit.is_none()
                && matches!(request.scope, crate::plan_sheets::Scope::Ids(_)))
        {
            change.selected = true;
            return change;
        }
        let Some(facade) = Facade::of(self, view, scene) else {
            change.is_empty = true;
            return change;
        };
        change.roof_windows = facade.roof_windows();
        let known = there(&page.drawing, &view.key, &facade, page, self);
        let mut wanted = Vec::new();
        if heights {
            let upright = known.iter().filter(|own| own.is_up && !own.is_overall);
            // Do not change the usual opening just because someone dropped its sill.
            let known = if upright.clone().any(|own| own.has_gap) {
                Vec::new()
            } else {
                upright
                    .max_by_key(|own| own.points.len())
                    .map(There::places)
                    .unwrap_or_default()
            };
            let (all, left, missing) = facade.heights(&known);
            wanted.extend(all);
            change.heights_left = left;
            change.missing_marks = missing;
        }
        if widths {
            let (all, askew) = facade.widths(&mut change.notes);
            wanted.extend(all);
            change.askew = askew;
        }
        change.is_empty = wanted.is_empty() && change.askew.is_empty();
        // Reserve complete chains before matching fragments. In particular a new secondary height
        // must not take the main chain just because both openings have the same head.
        let mut used = BTreeSet::new();
        wanted.retain(|want| {
            let found = known
                .iter()
                .filter(|own| !used.contains(&own.id) && own.covers(want))
                .min_by_key(|own| (!own.is_overall, own.points.len()));
            if let Some(own) = found {
                used.insert(own.id);
                false
            } else {
                true
            }
        });
        let mut new: [Vec<Wanted>; 2] = [Vec::new(), Vec::new()];
        wanted.sort_by_key(|want| (want.is_up, want.rank));
        for own in wanted {
            let [upright, level] = &mut new;
            let all = if own.is_up { upright } else { level };
            all.extend(compared(own, &known, &mut used, &mut change));
        }
        let [upright, level] = &mut new;
        upright.reverse();
        level.sort_by_key(|want| want.rank == 1);
        for all in new {
            let (lines, left) = placed(page, view, &facade, all);
            change.new.extend(lines);
            change.no_room.extend(left);
        }
        change
    }

    /// Try the line positions only. More room is not a promise that every number fits.
    fn what_helps(&mut self, old: &Arc<Drawing>, args: &Args, kinds: [bool; 2]) -> Option<Message> {
        let paper = old.paper();
        let papers = std::iter::successors(next_paper(paper), |own| next_paper(*own));
        let papers: Vec<_> = papers.take(TRIES).map(|own| (own, None)).collect();
        let scales = smaller_scales(old.scale).into_iter().skip(1).take(TRIES);
        let scales: Vec<_> = scales.map(|scale| (paper, Some(scale))).collect();
        let mut found = [papers, scales].into_iter().map(|tries| {
            tries.into_iter().find(|(paper, scale)| {
                let mut next = Drawing::clone(old);
                let lies = (*paper, old.orientation());
                let laid = self.stand_anew(&mut next).and_then(|()| {
                    self.lay_out(&mut next, lies, *scale, true)?;
                    self.page_now(&Arc::new(next))
                });
                let Ok(page) = laid else {
                    return false;
                };
                let views = Self::sides_of(&page, args).unwrap_or_default();
                let mut all = views.iter();
                !views.is_empty()
                    && all.all(|view| {
                        ground::is_ground(view)
                            || self.chains_for(&page, view, kinds).no_room.is_empty()
                    })
            })
        });
        let larger = found.next().flatten();
        let smaller = found.next().flatten();
        drop(found);
        // The page of the plan as it is comes back.
        self.page_now(old).ok()?;
        let paper = larger.map(|(paper, _)| {
            let (key, name) = (paper_key(paper), paper_key(paper).to_uppercase());
            (
                format!("on {name} (arrangeplan paper={key})"),
                format!("auf {name} („plananordnen papier={key}“)"),
            )
        });
        let scale = smaller.and_then(|(_, scale)| scale).map(|scale| {
            let words = |language| scale_words(scale, language);
            let [en, de] = [
                words(frato_drawing::Language::English),
                words(frato_drawing::Language::German),
            ];
            (
                format!("at {en} (plansetup scale={scale} arrange=true)"),
                format!("in {de} („planeinstellen maßstab={scale} anordnen=ja“)"),
            )
        });
        let (en, de): (Vec<String>, Vec<String>) = paper.into_iter().chain(scale).unzip();
        Some(if en.is_empty() {
            Message::new(
                "Move the views farther apart, or give each of them a plan of its own.",
                "Schieb die Ansichten weiter auseinander, oder gib jeder einen eigenen Plan.",
            )
        } else {
            Message::new(
                format!("There is more room {}.", en.join(" or ")),
                format!("Mehr Platz ist {}.", de.join(" oder ")),
            )
        })
    }
}

/// Compares a chain with those that are there. It comes back if it is new.
fn compared(
    wanted: Wanted,
    known: &[There],
    used: &mut BTreeSet<u64>,
    change: &mut Change,
) -> Option<Wanted> {
    let places = wanted.places();
    let alike = || {
        known
            .iter()
            .filter(|own| own.is_up == wanted.is_up && !own.is_overall)
    };
    // A continuation has all spans, although neither half has all places.
    if places.len() > 2
        && wanted
            .stops
            .windows(2)
            .all(|pair| alike().any(|own| own.has_span(pair)))
    {
        return None;
    }
    let elsewhere: Vec<f64> = alike()
        .filter(|own| own.is_up)
        .flat_map(There::places)
        .collect();
    let is_missing = |stop: &&Stop| !has(&elsewhere, stop.at);
    let short = alike().filter(|own| !used.contains(&own.id)).filter(|own| {
        let shared = own.shared_with(&wanted);
        shared >= 2 || (wanted.is_up && (shared > 0 || places.iter().any(|at| !own.is_beyond(*at))))
    });
    let whole = !wanted.is_up && wanted.rank == 1;
    if !whole
        && let Some(own) = short.max_by_key(|own| (own.shared_with(&wanted), own.points.len()))
    {
        used.insert(own.id);
        let there = own.places();
        let more: Vec<_> = wanted
            .stops
            .iter()
            .filter(is_missing)
            .filter(|stop| !has(&there, stop.at))
            .collect();
        let (_, high) = own.reach();
        // When an upper storey arrives, the old wall top is no longer the top mark.
        let grows = wanted.is_up
            && wanted.rank == 0
            && !has(&places, high)
            && more.iter().any(|stop| stop.at > high + SAME);
        let beyond = more
            .iter()
            .any(|stop| own.is_beyond(stop.at) && !(grows && stop.at > high));
        if !more.is_empty() && (own.has_gap || beyond || own.shared_with(&wanted) < 2) {
            change.unsure.push((own.id, more.len()));
            return None;
        }
        let more: Vec<Stop> = more.into_iter().cloned().collect();
        if !more.is_empty() {
            let visible = own.points.len() + more.len();
            if own.stored + more.len() <= MAX_POINTS {
                change.more.push((own.id, more));
            } else if own.can_split
                && visible <= MAX_POINTS
                && own.stored.saturating_sub(own.points.len()) + visible / 2 < MAX_POINTS
            {
                change.splits.push((own.id, own.points.clone(), more));
            } else {
                change.full.push(more.len());
            }
        }
        return None;
    }
    let is_new = wanted.stops.iter().any(|stop| is_missing(&stop));
    if places.len() > MAX_POINTS {
        change.full.push(places.len());
        return None;
    }
    is_new.then_some(wanted)
}

/// What the answer says of a view.
fn said_of(change: &Change, old: &Drawing, page: &Page) -> Vec<Message> {
    let name = &change.name;
    let mut said = change.notes.clone();
    let list = |all: &[&Wanted]| -> [String; 2] {
        let words = |of: fn(&Message) -> &str| {
            let all = all.iter().map(|own| of(&own.what));
            all.collect::<Vec<_>>().join(", ")
        };
        [words(|own| &own.en), words(|own| &own.de)]
    };
    let new: Vec<&Wanted> = change.new.iter().map(|(own, _)| own).collect();
    if !new.is_empty() {
        let [en, de] = list(&new);
        said.push(Message::new(
            format!("“{name}” has new dimensions: {en}."),
            format!("„{name}“ hat neue Maße: {de}."),
        ));
    }
    let numbers: BTreeMap<u64, String> = (old.own.iter())
        .map(|own| (own.id, own.numbers.join(" / ")))
        .collect();
    let called = |id: u64| {
        let known = page.numbers.get(&id).map(|own| own.join(" / "));
        let known = known.or_else(|| numbers.get(&id).cloned());
        known.unwrap_or_default()
    };
    for (id, stops) in &change.more {
        let (chain, count) = (called(*id), stops.len());
        said.push(if count == 1 {
            Message::new(
                format!("The chain {chain} in “{name}” got one more place."),
                format!("Die Maßkette {chain} in „{name}“ hat eine Stelle mehr."),
            )
        } else {
            Message::new(
                format!("The chain {chain} in “{name}” got {count} more places."),
                format!("Die Maßkette {chain} in „{name}“ hat {count} Stellen mehr."),
            )
        });
    }
    for count in &change.full {
        said.push(Message::new(
            format!("“{name}”: {count} places left out. A chain holds at most {MAX_POINTS} places, including those waiting for a part."),
            format!("„{name}“: {count} Stellen ausgelassen. In eine Maßkette passen höchstens {MAX_POINTS} Stellen, auch die ohne ihr Teil zählen."),
        ));
    }
    for (_, _, more) in &change.splits {
        let n = more.len();
        said.push(Message::new(
            format!("“{name}”: {n} places added on two chains. One chain holds at most {MAX_POINTS} places."),
            format!("„{name}“: {n} Stellen ergänzt und auf zwei Maßketten verteilt. Eine fasst höchstens {MAX_POINTS} Stellen."),
        ));
    }
    for (id, count) in &change.unsure {
        let chain = called(*id);
        let (en, de) = if *count == 1 {
            ("One place is".to_owned(), "fehlt eine Stelle".to_owned())
        } else {
            (
                format!("{count} places are"),
                format!("fehlen {count} Stellen"),
            )
        };
        said.push(Message::new(
            format!(
                "{en} missing in the chain {chain} in “{name}”. To rebuild it, delete the chain and measure again."
            ),
            format!(
                "Der Maßkette {chain} in „{name}“ {de}. Für eine neue Maßkette lösche diese und bemaße noch einmal."
            ),
        ));
    }
    if !change.no_room.is_empty() {
        let all: Vec<&Wanted> = change.no_room.iter().collect();
        let [en, de] = list(&all);
        said.push(Message::new(
            format!("There is no room in “{name}” for: {en}."),
            format!("In „{name}“ ist kein Platz für: {de}."),
        ));
    }
    if !change.missing_marks.is_empty() {
        let mut marks = change
            .missing_marks
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let more = change.missing_marks.len().saturating_sub(5);
        if more > 0 {
            marks.push_str(&format!(" (+{more})"));
        }
        said.push(Message::new(
            format!("Not measured in “{name}”: {marks}."),
            format!("In „{name}“ nicht bemaßt: {marks}."),
        ));
    }
    match change.heights_left {
        0 => {}
        1 => said.push(Message::new(
            format!("One height of an opening in “{name}” is in no chain."),
            format!("Eine Höhe einer Öffnung in „{name}“ steht in keiner Maßkette."),
        )),
        count => said.push(Message::new(
            format!("{count} heights of openings in “{name}” are in no chain."),
            format!("{count} Höhen von Öffnungen in „{name}“ stehen in keiner Maßkette."),
        )),
    }
    match change.roof_windows {
        0 => {}
        1 => said.push(Message::new(
            format!("One roof or dormer opening in “{name}” is not dimensioned."),
            format!("Eine Öffnung in Dach oder Gaube ist in „{name}“ nicht bemaßt."),
        )),
        n => said.push(Message::new(
            format!("“{name}”: {n} roof and dormer openings are not dimensioned."),
            format!("„{name}“: {n} Öffnungen in Dach und Gauben sind nicht bemaßt."),
        )),
    }
    let walls = change.askew.join(", ");
    match change.askew.len() {
        0 => {}
        1 => said.push(Message::new(
            format!("Wall {walls} is cut aslant in “{name}” and has no place in the widths."),
            format!("Wand {walls} ist in „{name}“ schräg geschnitten und fehlt in den Breiten."),
        )),
        count => said.push(Message::new(
            format!("{count} walls ({walls}) are cut aslant in “{name}” and have no place in the widths."),
            format!("{count} Wände ({walls}) sind in „{name}“ schräg geschnitten und fehlen in den Breiten."),
        )),
    }
    if change.selected {
        said.push(Message::new(
            format!("“{name}” shows only selected parts, not the building. No building dimensions were added."),
            format!("„{name}“ zeigt nur ausgewählte Teile, nicht das Gebäude. Es wurden keine Gebäudemaße ergänzt."),
        ));
    }
    if change.is_empty {
        said.push(Message::new(
            format!("“{name}” shows nothing that gives heights or widths."),
            format!("„{name}“ zeigt nichts, was Höhen oder Breiten vorgibt."),
        ));
    }
    said
}
