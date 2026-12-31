//! Plans: a whole truss, wall, roof or floor to scale, with part numbers, dimensions, sections and
//! a small part list. What a plan shows is described in `docs/specs/plans.md`.
//!
//! # What the session fills in for a plan
//!
//! One [`PlanInput`] per sheet. The session decides which parts belong on it and from where they are
//! looked at; scale, order on the sheet and every place are found here.
//!
//! - `parts`: one [`PlanPart`] for **every element**, not one per number. `blank`, `mesh` and
//!   `features` are exactly those of the part sheet, so with `start = part.extension.0` everything
//!   is moved by `start` along X. The `frame` is then the element's frame moved back by as much:
//!   `element.frame.moved(-element.frame.x() * start)`. Equal meshes may share one `Arc`. A body
//!   without a timber blank takes its box as [`Blank::Rect`](crate::Blank::Rect) and no features;
//!   its corners then come from the mesh.
//! - `filling` of a part: `Materials::look` says it for the name of the material. It decides how a
//!   cut face is filled.
//! - `views`: [`PlanView::new`] for a look from outside, [`PlanView::section`] for a cut through a
//!   point. The world's Z is up. A truss that stands along Y is seen from [`Direction::Left`] or
//!   [`Direction::Right`], one that stands askew from a [`Direction::Free`] square to it. A section
//!   gets the next letter of the alphabet, and all other views on the sheet show where it runs. To
//!   see the studs of a wall that has sheets on its face, cut in the plane between the two: a part
//!   that only touches the cut is not cut, one that lies before it is gone.
//! - `grid`: the building grid, if the project has one, as upright planes with names.
//! - `zero`: the height of the finished floor, or whatever counts as zero in the project. Without it
//!   heights count from the lowest edge of each view, which is right for a truss that is put
//!   together on the floor.
//! - `weight`: the sum over the parts, for the crane; `whole_weight` if there is more than what is drawn.
//! - `shows`: whether the parts are all of the thing, so that the title block says whose size it gives.
//! - `spots` and `remarks`: what is to be known at the crane, see [`PlanSpot`].
//! - Parts without a number get no label, so the session should number first or say so.
//!
//! [`SheetSettings`](crate::SheetSettings) are those of the part sheet; plans also use the larger ones.
//!
//! The answer is one [`Sheet`](crate::Sheet) for [`to_pdf`](crate::to_pdf),
//! [`to_svg`](crate::to_svg) and [`to_dxf`](crate::to_dxf). [`Sheet::omitted`](crate::Sheet::omitted)
//! counts dimensions and part numbers that found no room; the command should pass that on together
//! with the advice to take a larger sheet or fewer views. [`DrawingError::EmptyView`] names a section
//! that hits nothing, and [`DrawingError::DoesNotFit`] says that the paper is too small even at
//! 1:200. [`PlanInput::fingerprint`] needs no mesh to be up to date, as with the part sheet; it does
//! need the frames, so a part that was moved makes the plan outdated.

mod arrangement;
mod askew;
mod block;
mod bores;
mod clip;
mod drawn;
mod far;
mod fasteners;
mod filling;
mod fixings;
mod in_line;
mod input;
mod label;
mod left_out;
mod list;
mod of_part;
mod own;
mod picture;
mod section;
mod several;
mod spots;
mod standing_out;
mod traces;

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use frato_geom::{DVec2, DVec3, Plane};

pub(crate) use arrangement::find_clashes;
pub use arrangement::{Arrangement, ViewPlace};
pub use clip::{Clip, Ring};
pub use fasteners::{
    Drilled, FastenerGaps, FastenerLook, FastenerShape, FastenersMeasured, PlanFastener,
    PlanFasteners,
};
pub use fixings::{FixingRow, PlanFixing};
pub use in_line::off_line;
pub use input::{
    Dimensions, Direction, Drawn, DrawnKind, GridLine, HeightMark, InnerChain, MAX_GRID, MAX_PARTS,
    MAX_REMARKS, MAX_VIEWS, Marks, Note, PermitSheet, Pitch, PlanInput, PlanPart, PlanSpot,
    PlanView, Section, Shows, SpotKind, TEXT_HEIGHTS, WallFace,
};
pub(crate) use of_part::PutThere;
pub(crate) use own::draw_hatching;
pub use own::{
    FreeFastener, LineFrom, Near, NearPlaces, Own, OwnAngle, OwnArea, OwnContent, OwnDimension,
    OwnFill, OwnForm, OwnLegs, OwnLetters, OwnLevel, OwnNote, OwnPen, OwnPicture, OwnPoint,
    OwnRound, OwnShape, OwnShows, OwnSign, OwnText, OwnTip, OwnWay, Round, SeenEdge, SignKind,
    Station, Unit, ValueText, Writing,
};
pub use several::{PlanSource, WholePlan, plan_state};

use crate::canvas::Canvas;
use crate::chain::FIGURE;
use crate::error::{DrawingError, Result};
use crate::figures::Figures;
use crate::hidden::{Budget, crosses};
use crate::layout::{SheetSettings, rectangle};
use crate::part::SeenPart;
use crate::sheet::{Language, LineKind, Sheet};
use crate::things::{ByHand, Moves, Named, SheetView, ThingKind, tidy};
use crate::title::{self, Attempt, Block as Title};
use crate::title_data::{TitleField, TitleKind};
use crate::words::{Faces, Words, clean, number};
use block::{Block, Edit, Frame, Trace};
use far::Far;
use fasteners::Chosen;
use label::Labels;
use left_out::Remedy;
use list::PartList;
use picture::{Picture, Placed, whole_size};

/// The usual scales, and one more for a building that is too large for them.
const SCALES: [f64; 7] = [5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0];
/// Between two views.
const GAP: f64 = 6.0;
/// Between the views of two plans that share a sheet.
const APART: f64 = 12.0;
/// The note about what found no room stands in this line under the views.
const NOTE: f64 = 4.0;
/// The height of a line of remarks below it, and of its text.
const REMARK: (f64, f64) = (3.4, 2.2);
/// The further lines of a long remark begin this much further in.
const INDENT: f64 = 3.0;
/// An isometric view gives way to the others, but not below this size.
const LEAST_PICTURE: f64 = 25.0;
/// The part list takes at most this share of the sheet's height.
const MOST_LIST: f64 = 0.4;
/// Steps of work for one plan.
const WORK: u64 = 2_000_000_000;

/// Draws many parts together, in one or more views.
pub fn plan_sheet(input: &PlanInput, settings: &SheetSettings) -> Result<Sheet> {
    SeenPlan::new(Arc::new(input.clone()), settings.language)?.on(settings)
}

/// What was done by hand on a plan.
#[derive(Clone, Copy, Default)]
pub struct Edits<'a> {
    pub changes: &'a [ByHand],
    /// What somebody put there.
    pub own: &'a [Own],
    /// How lengths are written, where that is not as usual.
    pub writing: Writing,
}

/// What one view shows of the parts.
struct Look {
    /// Its place among the views of the input.
    view: usize,
    /// What stands over it.
    name: String,
    picture: Arc<Picture>,
    fixings: Vec<fixings::Visible>,
    rounds: own::Rounds,
}

/// What is seen of the parts in each view, for one or more papers. To find that out takes nearly all of the time,
/// and it is the same on every paper.
pub struct SeenPlan {
    input: Arc<PlanInput>,
    parts: Arc<Vec<Placed>>,
    looks: Vec<Look>,
    /// With it the plan is the sheet of a part.
    part: Option<Arc<SeenPart>>,
    /// What is left for the rest.
    budget: Budget,
}

impl SeenPlan {
    pub fn new(input: Arc<PlanInput>, language: Language) -> Result<Self> {
        let (seen, empty) = Self::of_all(input, language, &AtomicBool::new(false))?;
        match empty {
            Some(name) => Err(DrawingError::EmptyView(name)),
            None => Ok(seen),
        }
    }

    /// The same without the views in which nothing is left, as long as there is another one. A plan that is kept has to
    /// be drawn also when a section in it hits nothing any more. Once `stop` is set it ends with an error.
    pub fn of_what_is_left(
        input: Arc<PlanInput>,
        language: Language,
        stop: &AtomicBool,
    ) -> Result<Self> {
        Self::beside(None, input, language, stop)
    }

    /// The same beside another plan. If both have the same parts, what was found out about these serves for both.
    pub fn beside(
        other: Option<&Self>,
        input: Arc<PlanInput>,
        language: Language,
        stop: &AtomicBool,
    ) -> Result<Self> {
        if let Some(other) = other.filter(|other| other.input.parts == input.parts) {
            input.check()?;
            let (parts, budget) = (Arc::clone(&other.parts), Budget::of(WORK));
            let seen = Self::looked_at(input, parts, budget, Some(other), language, stop)?;
            return Self::if_any(seen);
        }
        Self::if_any(Self::of_all(input, language, stop)?)
    }

    /// Without views that show something it is nothing.
    fn if_any((seen, empty): (Self, Option<String>)) -> Result<Self> {
        match empty.filter(|_| seen.looks.is_empty()) {
            Some(name) => Err(DrawingError::EmptyView(name)),
            None => Ok(seen),
        }
    }

    /// What is seen, and the name of the first view that shows nothing.
    fn of_all(
        input: Arc<PlanInput>,
        language: Language,
        stop: &AtomicBool,
    ) -> Result<(Self, Option<String>)> {
        input.check()?;
        let mut budget = Budget::of(WORK);
        let parts: Vec<Placed> = input
            .parts
            .iter()
            .map(|part| Placed::new(part, &mut budget))
            .collect::<Result<_>>()?;
        Self::looked_at(input, Arc::new(parts), budget, None, language, stop)
    }

    /// A plan with nothing to show: only its title block, and the part list of what parts there are. What `other` knows
    /// of the same parts serves here too.
    pub fn blank(other: Option<&Self>, input: Arc<PlanInput>) -> Self {
        let mut budget = Budget::of(WORK);
        let known = other.filter(|other| other.input.parts == input.parts);
        let parts = known.map(|other| Arc::clone(&other.parts));
        let parts = parts.unwrap_or_else(|| {
            let parts = input.parts.iter();
            let placed = parts.map(|part| Placed::new(part, &mut budget));
            Arc::new(placed.collect::<Result<_>>().unwrap_or_default())
        });
        Self {
            input,
            parts,
            looks: Vec::new(),
            part: None,
            budget: Budget::of(WORK),
        }
    }

    /// The same parts in other views. Of those that stay as they are only the words are new.
    pub fn with_views(
        &self,
        views: Vec<PlanView>,
        language: Language,
        stop: &AtomicBool,
    ) -> Result<Self> {
        let input = PlanInput {
            views,
            ..PlanInput::clone(&self.input)
        };
        input.check()?;
        let (parts, budget) = (Arc::clone(&self.parts), Budget::of(WORK));
        let input = Arc::new(input);
        Self::if_any(Self::looked_at(
            input,
            parts,
            budget,
            Some(self),
            language,
            stop,
        )?)
    }

    fn looked_at(
        input: Arc<PlanInput>,
        parts: Arc<Vec<Placed>>,
        mut budget: Budget,
        before: Option<&Self>,
        language: Language,
        stop: &AtomicBool,
    ) -> Result<(Self, Option<String>)> {
        let mut looks = Vec::with_capacity(input.views.len());
        let mut empty = None;
        let known = before.and_then(|before| before.part.as_ref());
        let row = input.part.as_ref();
        let part = row.map(|row| SeenPart::again(known, row, language));
        let part = part.transpose()?;
        let views = input.views.iter().enumerate().zip(keys(&input));
        for (((view, own), key), name) in views.zip(names(&input, &Words::of(language))) {
            if stop.load(Ordering::Relaxed) {
                return Err(DrawingError::Limit("stopped"));
            }
            // Not every side of a part says something.
            let of_part = part.as_ref().map(|part| part.name_of(&key));
            let name = match of_part {
                Some(None) => continue,
                Some(Some(name)) => name.to_owned(),
                None => name,
            };
            let chosen = Chosen::of(&input.fasteners, &key);
            let known = before.and_then(|before| before.look_of(own, &chosen));
            let picture = match known {
                Some(picture) => Some(picture),
                None => clip::picture(&parts, own, &chosen, &mut budget)?.map(Arc::new),
            };
            match picture {
                Some(picture) => looks.push(Look {
                    view,
                    name,
                    fixings: fixings::seen(&input.fixings, own, &picture, &mut budget)?,
                    picture,
                    rounds: own::Rounds::new(),
                }),
                None => empty = empty.or(Some(name)),
            }
        }
        let seen = Self {
            input,
            parts,
            looks,
            part,
            budget,
        };
        Ok((seen, empty))
    }

    /// What was seen in a view like this one that makes the same of the fasteners.
    fn look_of(&self, view: &PlanView, chosen: &Chosen<'_>) -> Option<Arc<Picture>> {
        let keys = keys(&self.input);
        let mut looks = self.looks.iter();
        let own = looks.find(|look| {
            let own = self.input.views.get(look.view).zip(keys.get(look.view));
            own.is_some_and(|(own, key)| {
                several::is_same_look(own, view)
                    && Chosen::of(&self.input.fasteners, key).is_same(chosen)
            })
        });
        own.map(|own| Arc::clone(&own.picture))
    }

    pub fn input(&self) -> &Arc<PlanInput> {
        &self.input
    }

    /// The keys of its sections and their letters, also of those that hit nothing.
    pub fn letters(&self) -> Vec<(String, String)> {
        let own = keys(&self.input).into_iter().zip(letters(&self.input));
        own.filter_map(|(key, letter)| Some((key, letter?)))
            .collect()
    }

    pub fn largest_scale(&self) -> Option<f64> {
        self.input.largest_scale
    }

    /// The keys and the names of the views that show something.
    pub fn views(&self) -> Vec<(String, String)> {
        let keys = keys(&self.input);
        let looks = self.looks.iter();
        let own = looks.filter_map(|look| Some((keys.get(look.view)?.clone(), look.name.clone())));
        let picture = self.part.as_ref().map(|part| part.picture_name());
        own.chain(picture).collect()
    }

    /// The keys of the views that show something, and where right and up in them go in the world. A place of an
    /// [`OwnShape`] in a view is how far it is along these two.
    pub fn planes(&self) -> Vec<(String, DVec3, DVec3)> {
        let keys = keys(&self.input);
        let looks = self.looks.iter();
        let own = looks.filter_map(|look| {
            let viewer = &look.picture.viewer;
            Some((keys.get(look.view)?.clone(), viewer.right, viewer.up))
        });
        own.collect()
    }

    /// What it does not say of its fasteners on any view.
    pub fn fastener_gaps(&self) -> FastenerGaps {
        WholePlan::new(&[self.alone()]).fastener_gaps()
    }

    /// Draws it on this paper. The language has to be the one it was made with.
    pub fn on(&self, settings: &SheetSettings) -> Result<Sheet> {
        WholePlan::new(&[self.alone()]).on(settings)
    }

    /// Draws it with its views laid out anew at this scale. Without room they run over the edge.
    pub fn at_scale(&self, settings: &SheetSettings, scale: f64) -> Result<Sheet> {
        WholePlan::new(&[self.alone()]).at_scale(settings, scale)
    }

    /// Draws it with every view at its place, and with what was done by hand. Views that the arrangement does not have
    /// are left out.
    pub fn arranged(
        &self,
        settings: &SheetSettings,
        arrangement: &Arrangement,
        edits: &Edits<'_>,
    ) -> Result<Sheet> {
        WholePlan::new(&[self.alone()]).arranged(settings, arrangement, edits)
    }

    fn alone(&self) -> PlanSource<'_> {
        PlanSource {
            prefix: "",
            seen: self,
        }
    }

    /// The part that is seen at a place of a sheet, by [`PlanPart::id`], in one of the views of that sheet.
    pub fn part_at(&self, view: &SheetView, place: DVec2) -> Result<Option<u64>> {
        let Some(picture) = self.picture(view) else {
            return Ok(None);
        };
        let at = picture.viewer.flat(view.point(place));
        let index = picture.part_at(at, &mut self.budget.again())?;
        let id = index.map(|index| picture.id(index));
        Ok(id.filter(|id| *id != 0))
    }

    fn picture(&self, view: &SheetView) -> Option<&Picture> {
        let keys = keys(&self.input);
        let mut looks = self.looks.iter();
        let look = looks.find(|look| keys.get(look.view) == Some(&view.key));
        look.map(|look| look.picture.as_ref())
    }
}

/// What was changed by hand on the places of dimension lines in a view.
fn edits_of(view: &str, picture: &Picture, changes: &[ByHand]) -> Vec<Edit> {
    let flat = |points: &[DVec3]| {
        let points = points.iter().map(|at| picture.viewer.flat(*at));
        points.collect()
    };
    let changes = changes.iter();
    let changes = changes.filter(|own| !own.add.is_empty() || !own.drop.is_empty());
    let own = changes.map(|own| {
        let keys = std::iter::once(&own.key).chain(&own.also);
        let within = |key: &String| {
            let key = key.strip_prefix(view)?.strip_prefix('/')?;
            Some(key.to_owned())
        };
        Edit {
            keys: keys.filter_map(within).collect(),
            add: flat(&own.add),
            drop: flat(&own.drop),
        }
    });
    own.filter(|own| !own.keys.is_empty()).collect()
}

/// The keys of the labels of fasteners that somebody hid in a view.
fn hidden_labels(changes: &[ByHand], view: &str, prefix: &str) -> BTreeSet<String> {
    let hidden = changes.iter().filter(|own| own.is_hidden);
    let keys = hidden.flat_map(|own| {
        let keys = std::iter::once(&own.key).chain(&own.also);
        let own = keys.filter_map(|key| key.strip_prefix(view)?.strip_prefix('/'));
        let own = own.filter(|key| key.starts_with(prefix));
        own.map(str::to_owned)
    });
    keys.collect()
}

impl PlanInput {
    /// The keys that its views have on a sheet, in their order.
    pub fn keys(&self) -> Vec<String> {
        keys(self)
    }
}

/// The keys of the views, each once: what the caller calls them, or else from where they look.
fn keys(input: &PlanInput) -> Vec<String> {
    let own = input.views.iter().map(|view| match view.direction {
        _ if !view.id.is_empty() => tidy(&view.id),
        _ if view.cut.is_some() => "section".to_owned(),
        Direction::Front => "front".to_owned(),
        Direction::Back => "back".to_owned(),
        Direction::Left => "left".to_owned(),
        Direction::Right => "right".to_owned(),
        Direction::Top => "top".to_owned(),
        Direction::Bottom => "bottom".to_owned(),
        Direction::Isometric => "isometric".to_owned(),
        Direction::Free { .. } => "view".to_owned(),
    });
    each_once(own)
}

/// Keys with a number behind those that were there before.
fn each_once(keys: impl Iterator<Item = String>) -> Vec<String> {
    let mut used: Vec<String> = Vec::new();
    for key in keys {
        let mut number = 1;
        let mut own = key.clone();
        while used.contains(&own) {
            number += 1;
            own = format!("{key}-{number}");
        }
        used.push(own);
    }
    used
}

/// Letters of another height: the views are drawn with the usual ones on a paper as much larger or smaller, and then
/// brought to size.
fn zoom_of(input: &PlanInput) -> f64 {
    input.text.map_or(1.0, |text| FIGURE / text)
}

/// A view without what does not change how its parts look: its names, letters, numbers and rings.
fn looks_alike(view: &PlanView) -> PlanView {
    let mut own = view.clone();
    (own.id, own.name, own.letter) = (String::new(), String::new(), None);
    (own.numbers, own.numbers_if_room, own.equal_runs) = (false, false, false);
    (own.traces, own.rings, own.notes) = (Vec::new(), Vec::new(), Vec::new());
    own.no_hatching = false;
    // Only whether they are there counts.
    own.marks = own.marks.map(|_| Marks::default());
    own
}

/// The views of a plan with all that belongs to them, but for where the others are cut.
fn frames<'a>(input: &'a PlanInput, looks: &'a [Look]) -> Vec<Frame<'a>> {
    let zoom = zoom_of(input);
    let keys = keys(input);
    let looks_at = |look: &'a Look| Some((look, input.views.get(look.view)?));
    let looks = looks.iter().filter_map(looks_at);
    let letters = letters(input);
    looks
        .map(|(look, view)| {
            let picture = &look.picture;
            let is_flat = view.direction != Direction::Isometric;
            Frame {
                view,
                parts: &[],
                key: keys.get(look.view).cloned().unwrap_or_default(),
                picture,
                fixings: &look.fixings,
                name: look.name.clone(),
                overall: is_flat && view.dimensions != Dimensions::None && view.clip.is_none(),
                equal_runs: view.equal_runs,
                marks: view.marks.clone(),
                traces: if is_flat {
                    traces_elsewhere(view, picture)
                } else {
                    Vec::new()
                },
                letter: letters.get(look.view).cloned().flatten(),
                input,
                scale: None,
                grid: if is_flat {
                    grid(input, picture)
                } else {
                    [Vec::new(), Vec::new()]
                },
                zero: input.zero,
                figures: input.figures,
                solid_timber: view.solid_timber,
                zoom,
                plain_letters: input.text.is_some(),
                heights: &view.heights,
                writing: Writing::default(),
                edits: Vec::new(),
                north: view
                    .north
                    .and_then(|way| picture.viewer.flat(way).try_normalize()),
                ground: view.ground,
                dug: (view.dug.iter())
                    .map(|ends| ends.map(|at| picture.viewer.flat(at)))
                    .collect(),
                faces: view
                    .faces
                    .iter()
                    .map(|face| {
                        let out = picture.viewer.flat(face.out).normalize_or_zero();
                        let ends = [face.foot, face.top].map(|at| picture.viewer.flat(at));
                        (ends, out)
                    })
                    .collect(),
            }
        })
        .collect()
}

/// The names of the sections whose line is in none of the other views, if one of these looks from outside.
fn unmarked(frames: &[Frame<'_>]) -> Vec<String> {
    let is_detail = |own: &Frame<'_>| own.view.clip.is_some_and(|clip| clip.is_detail);
    let could_show = |own: &&Frame<'_>| {
        !is_detail(own) && own.view.cut.is_none() && own.view.direction != Direction::Isometric
    };
    if !frames.iter().any(|own| could_show(&own)) {
        return Vec::new();
    }
    let is_unmarked = |own: &&Frame<'_>| {
        let key = clip::tidy_path(&own.key);
        let mut traces = frames.iter().flat_map(|other| &other.traces);
        own.view.cut.is_some() && !is_detail(own) && !traces.any(|trace| trace.key == key)
    };
    let own = frames.iter().filter(is_unmarked);
    own.map(|own| own.name.clone()).collect()
}

/// The parts without a place that each view shows.
fn placeless(blocks: &[Block<'_>]) -> Vec<(String, Vec<u64>)> {
    let own = blocks.iter().map(|block| {
        let parts = block.placeless().into_iter();
        let ids = parts.map(|index| block.frame.picture.id(index)).collect();
        (block.frame.name.clone(), ids)
    });
    own.filter(|(_, ids): &(String, Vec<u64>)| !ids.is_empty())
        .collect()
}

/// What a sheet says about the parts without a place: in which views, how many, and the numbers and names they have.
fn said_placeless(blocks: &[Block<'_>], input: &PlanInput, words: &Words) -> Option<String> {
    let (mut views, mut names) = (Vec::new(), Vec::new());
    let (mut parts, mut known) = (BTreeSet::new(), BTreeSet::new());
    for block in blocks {
        let own = block.placeless();
        if !own.is_empty() {
            views.push(clean(&block.frame.name));
        }
        for index in own {
            // The view may come from another source of the plan, with other parts.
            let id = block.frame.picture.id(index);
            parts.insert(id);
            let is_it = |part: &&PlanPart| part.id == id;
            let part = input.parts.get(index).filter(is_it);
            let part = part.or_else(|| input.parts.iter().find(is_it));
            let name = part.map(|part| clean(&format!("{} {}", part.part_number, part.name)));
            let name = name.filter(|name| !name.trim().is_empty());
            if let Some(name) = name.filter(|name| known.insert(name.clone())) {
                names.push(name);
            }
        }
    }
    if parts.is_empty() {
        return None;
    }
    let said = format!(
        "{} ({}): {}",
        words.placeless,
        views.join(", "),
        parts.len()
    );
    Some(if names.is_empty() {
        said
    } else {
        format!("{said} – {}", names.join(", "))
    })
}

/// How the views share the sheet.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Together {
    /// Views of one plan.
    One,
    /// Those of several plans.
    Several,
}

/// How the views find their places.
#[derive(Clone, Copy)]
enum How<'a> {
    /// In rows, at the largest scale that has room.
    Free(Together),
    /// In rows at this scale, whether there is room or not.
    At(f64),
    /// Each at its place, with what was done by hand.
    Fixed(&'a Arrangement, &'a Edits<'a>),
}

/// The views in their places, on a canvas whose letters have the usual height.
struct Laid<'a> {
    /// That of the sheet.
    scale: f64,
    /// The height of the title block and the part list.
    strip: f64,
    blocks: Vec<Block<'a>>,
    /// The lower left corner of each picture.
    places: Vec<DVec2>,
}

fn drawn_on(
    input: &PlanInput,
    (parts, frames, state): (&[Placed], &[Frame<'_>], &str),
    budget: &Budget,
    settings: &SheetSettings,
    how: How<'_>,
) -> Result<Sheet> {
    let faces = Faces::load()?;
    let words = Words::of(settings.language);
    let zoom = zoom_of(input);
    let kind = kind_of(input, settings);
    let size = settings.size();
    let (low, high) = settings.frame();
    let listed = if input.without_list { &[] } else { parts };
    let list = PartList::new(listed, settings.language, &words);
    let remark_width = (high.x - low.x) * zoom - 3.0 - INDENT;
    let counting = said_counting(frames, settings.language, &faces, how);
    let remarks: Vec<(f64, String)> = input
        .remarks
        .iter()
        .chain(&input.reading)
        .chain(&counting)
        .flat_map(|remark| {
            let indents = std::iter::once(0.0).chain(std::iter::repeat(INDENT));
            indents.zip(faces.wrap(remark, REMARK.1, remark_width))
        })
        .collect();
    let below = remarks.iter().fold(NOTE, |below, _| below + REMARK.0);
    let area = |strip: f64| {
        let foot = DVec2::new(low.x, low.y + strip) * zoom;
        (foot + DVec2::new(1.0, below + 1.0), high * zoom - 1.0)
    };
    // With the views in `bare` without the places that are left out where they would cost scale.
    let lay_with = |title_block: &Title<'_>, smallest: f64, is_forced: bool, bare: &[bool]| {
        let least = title_block.strip();
        let list_width = high.x - title_block.width() - low.x - 5.0;
        // A long list may take room from the views as long as they keep their scale.
        let most = (MOST_LIST * size.y).max(least);
        let wanted = if size.y > size.x && list.is_cut(list_width, &faces) {
            least
        } else {
            (list.height(list_width) + 3.0).clamp(least, most)
        };
        let mut steps = (0..=10).map(|step| wanted + (least - wanted) * f64::from(step) / 10.0);
        if let How::Fixed(own, _) = how {
            let views = frames.iter().filter_map(|frame| {
                let view = own.view(&frame.key)?;
                let look = (view.scale.unwrap_or(own.scale) / zoom, view.is_bare);
                let block = Block::new(frame, look, settings.language, &faces);
                Some((block, view.at * zoom))
            });
            let (blocks, places): (Vec<_>, Vec<_>) = views.unzip();
            // The title block never takes more than it had, unless the views leave it more.
            let has_room = |strip: &f64| {
                let foot = area(*strip).0.y - 0.01;
                let mut views = blocks.iter().zip(&places);
                *strip <= own.foot + 0.01 || views.all(|(block, at)| at.y - block.before.y >= foot)
            };
            let strip = steps.find(has_room).or(is_forced.then_some(least))?;
            return Some(Laid {
                scale: own.scale,
                strip,
                blocks,
                places,
            });
        }
        let place = |strip: f64, scales: (f64, f64)| {
            let area = area(strip);
            let own = (scales.0 / zoom, scales.1 / zoom);
            let blocks = blocks((frames, bare), own, settings, &faces);
            let together = match how {
                How::Free(together) => together,
                How::At(_) | How::Fixed(..) => Together::One,
            };
            let places = arrange(&blocks, area.1 - area.0, together, is_forced)?;
            let places = places.into_iter().map(|at| area.0 + at).collect();
            Some(Laid {
                scale: scales.0,
                strip,
                blocks,
                places,
            })
        };
        let mut scales = scales(input, frames, how)
            .filter(|scales| matches!(how, How::At(_)) || scales.0 <= smallest);
        let scales = scales.find(|scales| place(least, *scales).is_some())?;
        steps.find_map(|strip| place(strip, scales))
    };
    let lay = |title_block: &Title<'_>, smallest: f64, is_forced: bool| {
        let whole = lay_with(title_block, smallest, is_forced, &[]);
        let has_further: Vec<bool> = frames.iter().map(Frame::has_further).collect();
        if matches!(how, How::Fixed(..)) || !has_further.contains(&true) {
            return whole;
        }
        let mut best = lay_with(title_block, smallest, is_forced, &has_further)?;
        if whole.as_ref().is_some_and(|own| own.scale <= best.scale) {
            return whole;
        }
        // The views get them back one by one as long as the scale stays.
        let mut bare = has_further.clone();
        for (index, _) in has_further.iter().enumerate().filter(|(_, has)| **has) {
            let mut tried = bare.clone();
            tried
                .iter_mut()
                .skip(index)
                .take(1)
                .for_each(|own| *own = false);
            let laid = lay_with(title_block, smallest, is_forced, &tried);
            if let Some(laid) = laid.filter(|own| own.scale <= best.scale) {
                (best, bare) = (laid, tried);
            }
        }
        Some(best)
    };
    let blank = Sheet::blank(size, 1.0, String::new(), String::new());
    let edits = match how {
        How::Fixed(_, edits) => *edits,
        How::Free(_) | How::At(_) => Edits::default(),
    };
    let title_of = |field: &TitleField, sheet: &Sheet| {
        let known = title_value(field, kind, input, parts, sheet, settings.language, &words);
        let unit = edits
            .writing
            .unit
            .filter(|_| *field == TitleField::Measures);
        let unit = unit.map(Unit::sign);
        known
            .map(|(label, text)| match unit {
                None => (label, text),
                // What the values go to, axes or faces, stays as it is.
                Some(unit) => {
                    let rest = text.strip_prefix(words.in_mm).unwrap_or_default();
                    (label, format!("in {unit}{rest}"))
                }
            })
            .map(|(label, text)| match field {
                TitleField::Measures if own::has_metres(&edits) && text != words.in_metres => {
                    (label, format!("{text}, {}", words.level_marks))
                }
                _ => (label, text),
            })
    };
    let is_blank = |field: &TitleField| {
        title::is_blank(field, kind, settings, &words, |field| {
            title_of(field, &blank)
        })
    };
    let keys = each_once(frames.iter().map(|frame| frame.key.clone()));
    let draw_with = |title_block: &Title<'_>,
                     laid: &Laid<'_>,
                     covers_rings: bool|
     -> Result<Attempt> {
        let mut budget = budget.again();
        let strip = laid.strip;
        let area = area(strip);
        let block = DVec2::new(high.x - title_block.width(), low.y);
        let list_width = block.x - low.x - 5.0;
        let is_elsewhere = size.y > size.x && list.is_cut(list_width, &faces);

        let title = clean(&format!("{} {}", input.number, input.name));
        let scale = named_scale(laid, edits.changes);
        let mut sheet = Sheet::blank(size, scale, title, state.to_owned());
        sheet.author = settings.author();
        sheet.is_block_cut = title_block.is_cut;
        sheet.foot = strip;
        sheet.placeless = placeless(&laid.blocks);
        let askew = laid.blocks.iter().filter(|block| block.frame.is_askew());
        sheet.askew = askew.map(|block| block.frame.name.clone()).collect();
        let askew = sheet.askew.clone();
        sheet.unmarked = unmarked(frames);
        let mut canvas = Canvas::new(sheet, &faces);
        let begin = |canvas: &mut Canvas<'_>, kind, key: &str| {
            canvas.begin(kind, Moves::Not, Named::plain(key));
        };
        begin(&mut canvas, ThingKind::Frame, "sheet/frame");
        canvas.line(LineKind::Frame, rectangle(low, high));
        let border = title_block.border(low, high.x, low.y + strip);
        canvas.line(LineKind::Frame, border);
        let of_sheet = canvas.sheet.clone();
        begin(&mut canvas, ThingKind::TitleBlock, "sheet/title");
        title_block.draw(
            &mut canvas,
            DVec2::new(high.x, low.y),
            settings,
            &words,
            |field| title_of(field, &of_sheet),
        );
        if !input.without_list {
            begin(&mut canvas, ThingKind::PartList, "sheet/list");
            let corners = [
                low + DVec2::new(2.5, 1.0),
                DVec2::new(block.x - 2.5, low.y + strip - 1.0),
            ];
            if is_elsewhere {
                list.draw_elsewhere(&mut canvas, corners[0], corners[1], &words);
            } else {
                list.draw(&mut canvas, corners[0], corners[1], &words);
            }
        }

        canvas.finish(&[], 1.0);
        let mut sheet = canvas.sheet;
        let of_views = Sheet::blank(size * zoom, 1.0, String::new(), String::new());
        let mut canvas = Canvas::new(of_views, &faces);
        let views = laid.blocks.iter().zip(&laid.places);
        // Where a view was put over the edge, its values stand there as well.
        let foot = area.0;
        let area = match how {
            How::Free(_) => area,
            How::At(_) | How::Fixed(..) => views.clone().fold(area, |(low, high), (block, at)| {
                let ends = (*at - block.before, *at + block.size + block.after);
                (low.min(ends.0), high.max(ends.1))
            }),
        };
        canvas.keep_inside(area.0, area.1);
        canvas.cover_rings(covers_rings);
        let placed: Vec<(&Block<'_>, DVec2, Option<u32>)> = views
            .zip(&keys)
            .map(|((block, at), key)| {
                let name = Named::plain(key);
                let view = canvas.add_in(None, ThingKind::View, Moves::Not, name);
                canvas.sheet.views.push(block.on_sheet(key, *at));
                (block, *at, view)
            })
            .collect();
        let is_flat = |own: &&(&Block<'_>, DVec2, Option<u32>)| {
            own.0.frame.view.direction != Direction::Isometric
        };
        for (block, at, _) in placed.iter().filter(is_flat) {
            spots::keep_free(&mut canvas, block, *at, &block.frame.input.spots);
        }
        for (block, at, view) in &placed {
            canvas.draw_view(*view);
            block.draw(&mut canvas, *at, settings.language);
        }
        let mut fixing_labels = Vec::new();
        for (block, at, view) in placed.iter().filter(is_flat) {
            canvas.draw_view(*view);
            let hidden = hidden_labels(edits.changes, &block.frame.key, "fixing/");
            fixing_labels.push(fixings::draw(
                &mut canvas,
                block,
                *at,
                &hidden,
                &mut budget,
            )?);
        }
        let mut hatching = Vec::new();
        if !edits.own.is_empty() {
            // Its values may stand wherever there is paper, and beside it where a view does.
            let area = canvas.area();
            canvas.keep_inside(area.0.min(low * zoom), area.1.max(high * zoom));
            let field = |field: &TitleField| {
                let own = title::common(field, kind, settings, &words).map(|(_, text)| text);
                own.or_else(|| title_of(field, &of_sheet).map(|(_, text)| text))
            };
            let of_sheet = own::OfSheet {
                language: settings.language,
                zoom,
                scale,
                field: &field,
            };
            hatching = own::draw(&mut canvas, &placed, edits.own, &of_sheet);
            canvas.keep_inside(area.0, area.1);
        }
        for (block, at, view) in &placed {
            canvas.draw_view(*view);
            block.draw_slopes(&mut canvas, *at, settings.language, &mut budget)?;
        }
        for (block, at, view) in placed.iter().filter(is_flat) {
            canvas.draw_view(*view);
            spots::mark(&mut canvas, block, *at, &block.frame.input.spots);
        }
        canvas.clear_texts_on_rings();
        if let Some((block, at, view)) = placed.iter().find(is_flat) {
            canvas.draw_view(*view);
            spots::name(&mut canvas, block, *at, &block.frame.input.spots);
        }
        for (block, at, view) in &placed {
            canvas.draw_view(*view);
            drawn::notes(&mut canvas, block, *at, block.frame.view);
            bores::labels(&mut canvas, block, *at, settings.language);
        }
        // What is written from here on stays near its view.
        let keep_near = |canvas: &mut Canvas<'_>, block: &Block<'_>, at: DVec2| {
            let (low, high) = (at - block.before, at + block.size + block.after);
            canvas.keep_inside((low - GAP).max(area.0), (high + GAP).min(area.1));
        };
        // Failing that it may stand wherever the sheet is empty.
        let page = (area.0.max(foot), area.1.min(high * zoom - 1.0));
        let taken = OnceCell::new();
        let boxes = |without: usize| Far {
            page,
            taken: &taken,
            others: (placed.iter().enumerate())
                .filter(|(at, _)| *at != without)
                .map(|(_, (block, at, _))| (*at - block.before, *at + block.size + block.after))
                .collect(),
        };
        let fars: Vec<Far<'_>> = (0..placed.len()).map(boxes).collect();
        for ((block, at, view), far) in placed.iter().zip(&fars) {
            let own = block.frame.view;
            if own.numbers {
                let parts = block.frame.input.parts.iter();
                let labels: Vec<String> = parts.map(|part| clean(&part.part_number)).collect();
                canvas.draw_view(*view);
                keep_near(&mut canvas, block, *at);
                let labels = Labels {
                    block,
                    at: *at,
                    names: &labels,
                    layers: &own.layers,
                    if_room: own.numbers_if_room,
                    far,
                };
                labels.draw(&mut canvas, &mut budget)?;
            }
        }
        let with_far = placed.iter().zip(&fars);
        for (((block, at, view), far), labels) in
            with_far.filter(|(own, _)| is_flat(own)).zip(fixing_labels)
        {
            let own = block.frame.view;
            canvas.draw_view(*view);
            keep_near(&mut canvas, block, *at);
            fasteners::distances(&mut canvas, block, *at, settings.language);
            fixings::label(&mut canvas, labels, far);
            if own.numbers {
                let hidden = hidden_labels(edits.changes, &block.frame.key, "fastening/");
                let words = (&hidden, words.covered);
                let how = (own.numbers_if_room, far);
                fasteners::labels(&mut canvas, block, *at, words, how);
            }
        }
        canvas.finish(edits.changes, zoom);
        let first = canvas.sheet.things.len();
        for (block, at, view) in &placed {
            let own = view.and_then(|own| usize::try_from(own).ok());
            let own = own.and_then(|own| canvas.sheet.things.get(own));
            if own.is_some_and(|own| own.is_hidden) {
                continue;
            }
            canvas.draw_view(*view);
            drawn::dashed(&mut canvas, block, *at, &block.frame.view.drawn);
            block.draw_hatching(&mut canvas, *at);
        }
        own::draw_hatching(&mut canvas, &hatching);
        canvas.draw_view(None);
        if !matches!(how, How::Free(_)) {
            let list = if input.without_list { block.x } else { low.x };
            let foot = DVec2::new(list, low.y + strip);
            find_clashes(&mut canvas.sheet, [low, high, foot].map(|at| at * zoom));
        }
        begin(&mut canvas, ThingKind::Remarks, "sheet/remarks");
        let mut said = Vec::new();
        {
            // At the largest scale a larger sheet would not help.
            let is_largest = input.largest_scale.is_some_and(|scale| laid.scale <= scale);
            let remedy = match how {
                How::Fixed(..) if input.permit.is_some() && !is_largest => Remedy::LargerSheet,
                How::At(_) | How::Fixed(..) => Remedy::LargerScale,
                How::Free(_) if !is_largest => Remedy::LargerSheet,
                // Whoever asks for the plans of a permit says their scale. A ground plan has the one it has.
                How::Free(_) if input.permit.is_some() => Remedy::LargerScale,
                How::Free(_) => Remedy::Nothing,
            };
            said.extend(left_out::said(
                &canvas.sheet,
                &words,
                settings.language,
                remedy,
            ));
        }
        let unlabelled = canvas.sheet.unlabelled;
        said.extend((unlabelled > 0).then(|| format!("{}: {unlabelled}", words.unlabelled)));
        // Where a view as a whole is askew, that says more than the word about single timbers.
        said.extend(if askew.is_empty() {
            input.shortened.then(|| words.askew.to_owned())
        } else {
            let names: Vec<String> = askew.iter().map(|name| clean(name)).collect();
            Some(format!("{}: {}", names.join(", "), words.view_askew))
        });
        said.extend(said_placeless(&laid.blocks, input, &words));
        if !said.is_empty() {
            let at = foot + DVec2::new(1.0, 0.6 - NOTE);
            let height = if input.text.is_some() { FIGURE } else { 2.0 };
            let room = (high.x - low.x) * zoom - 3.0;
            let text = faces.fit(&said.join(" · "), height, true, room);
            canvas.text(at, false, height, true, &text);
        }
        let mut line = foot + DVec2::new(1.0, 0.6 - NOTE);
        for (indent, text) in &remarks {
            line.y -= REMARK.0;
            canvas.text(line + DVec2::X * *indent, false, REMARK.1, false, text);
        }
        canvas.close(first);
        sheet.take(canvas.sheet, 1.0 / zoom);
        Ok(Attempt { sheet, brief: 0 })
    };
    let draw = |title_block: &Title<'_>, smallest: f64, is_forced: bool| {
        let laid = lay(title_block, smallest, is_forced).ok_or(DrawingError::DoesNotFit)?;
        let drawn = draw_with(title_block, &laid, false)?;
        let lost = |own: &Attempt| (own.sheet.omitted, own.sheet.squeezed);
        // Free lifting points must cost no number and no larger sheet.
        if input.spots.is_empty() || lost(&drawn) == (0, 0) {
            return Ok(drawn);
        }
        let other = draw_with(title_block, &laid, true)?;
        Ok(if lost(&other) < lost(&drawn) {
            other
        } else {
            drawn
        })
    };
    let drawn = |is_forced: bool| {
        title::drawn_first(
            settings,
            kind,
            &SCALES,
            is_blank,
            |title_block, smallest| draw(title_block, smallest, is_forced),
        )
    };
    match (drawn(false), how) {
        (
            Err(DrawingError::DoesNotFit | DrawingError::TitleTooHigh),
            How::At(_) | How::Fixed(..),
        ) => drawn(true),
        (drawn, _) => drawn,
    }
}

/// What the title block of a sheet with several plans says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SheetHead {
    pub number: String,
    pub name: String,
    pub permit: Option<PermitSheet>,
}

/// Draws several plans on one sheet at one scale, in rows from the top with room between them. What lies beside each
/// other has equal heights of the building on one line. It is for plans that are alike in their letters and figures and
/// have no part list, part numbers or marked places. The keys of the views of the second one begin with `s2/`, and so on.
pub fn shared_sheet(
    plans: &[&SeenPlan],
    head: &SheetHead,
    settings: &SheetSettings,
) -> Result<Sheet> {
    let first = plans.first().ok_or(DrawingError::BadPlan("views"))?;
    let is_plain = |plan: &&SeenPlan| {
        let own = &plan.input;
        own.without_list
            && own.spots.is_empty()
            && own.text == first.input.text
            && own.figures == first.input.figures
            && !own.views.iter().any(|view| view.numbers)
    };
    let views = plans.iter().map(|plan| plan.input.views.len());
    if !plans.iter().all(is_plain) || views.sum::<usize>() > MAX_VIEWS {
        return Err(DrawingError::BadPlan("views"));
    }
    let prefixes = (1..).map(|number: usize| match number {
        1 => String::new(),
        _ => format!("s{number}/"),
    });
    let named: Vec<(String, &SeenPlan)> = prefixes.zip(plans.iter().copied()).collect();
    let sources = named
        .iter()
        .map(|(prefix, seen)| PlanSource { prefix, seen });
    let sources: Vec<PlanSource<'_>> = sources.collect();
    WholePlan::new(&sources).headed(head).on(settings)
}

/// What the plans on one sheet say below the views, every sentence once.
fn remarks_of<'a>(plans: impl Iterator<Item = &'a PlanInput>) -> Vec<String> {
    let mut said: Vec<&str> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    for plan in plans {
        for (at, remark) in plan.remarks.iter().chain(&plan.reading).enumerate() {
            let sentences = remark.split_inclusive(". ").map(str::trim_end);
            let mut new = Vec::new();
            for sentence in sentences {
                if !said.contains(&sentence) {
                    said.push(sentence);
                    new.push(sentence);
                }
            }
            let new = new.join(" ");
            match lines.get_mut(at) {
                _ if new.is_empty() => {}
                Some(line) => *line = format!("{line} {new}"),
                None => lines.push(new),
            }
        }
    }
    lines
}

/// The whole part list of a plan on sheets of its own, for one that has more rows than its sheet has room for. They are
/// landscape unless the settings say that they are upright.
pub fn plan_lists(input: &PlanInput, settings: &SheetSettings) -> Result<Vec<Sheet>> {
    input.check()?;
    let faces = Faces::load()?;
    let words = Words::of(settings.language);
    let mut budget = Budget::of(WORK);
    let parts = input.parts.iter();
    let parts = parts.map(|part| Placed::new(part, &mut budget));
    let parts: Vec<Placed> = parts.collect::<Result<_>>()?;
    let kind = kind_of(input, settings);
    let size = settings.size();
    let (low, high) = settings.frame();
    let value = |field: &TitleField, sheet: &Sheet| {
        let known = title_value(field, kind, input, &parts, sheet, settings.language, &words);
        known.map(|(label, text)| match field {
            // Nothing is drawn on it.
            TitleField::Scale => (label, "–".to_owned()),
            TitleField::Name | TitleField::Content => {
                (label, format!("{text}, {}", words.part_list))
            }
            _ => (label, text),
        })
    };
    let blank = Sheet::blank(size, 1.0, String::new(), String::new());
    let is_blank = |field: &TitleField| {
        title::is_blank(field, kind, settings, &words, |field| value(field, &blank))
    };
    let mut rest = PartList::new(&parts, settings.language, &words);
    let mut sheets = Vec::new();
    while !rest.is_empty() {
        let mut shown = 0;
        let draw = |block: &Title<'_>, _: f64| {
            let strip = low.y + block.strip();
            let title = format!("{} {}, {}", input.number, input.name, words.part_list);
            let sheet = Sheet::blank(size, 1.0, clean(&title), input.fingerprint());
            let mut canvas = Canvas::new(sheet, &faces);
            canvas.sheet.author = settings.author();
            canvas.sheet.is_block_cut = block.is_cut;
            canvas.line(LineKind::Frame, rectangle(low, high));
            canvas.line(LineKind::Frame, block.border(low, high.x, strip));
            let of_sheet = canvas.sheet.clone();
            let at = DVec2::new(high.x, low.y);
            block.draw(&mut canvas, at, settings, &words, |field| {
                value(field, &of_sheet)
            });
            let corners = [DVec2::new(low.x + 2.5, strip + 1.0), high - 2.5];
            let page = rest.page(corners[1] - corners[0]);
            shown = page.len();
            page.draw(&mut canvas, corners[0], corners[1], &words);
            Ok(Attempt {
                sheet: canvas.sheet,
                brief: 0,
            })
        };
        sheets.push(title::drawn_first(settings, kind, &SCALES, is_blank, draw)?);
        rest.skip(shown.max(1));
    }
    Ok(sheets)
}

/// What stands over each view: its own name, or the direction, or the letter of the section.
fn names(input: &PlanInput, words: &Words) -> Vec<String> {
    let letters = letters(input);
    input
        .views
        .iter()
        .zip(letters)
        .map(|(view, letter)| {
            let own = clean(&view.name);
            let own: String = own.chars().take(60).collect();
            if view.clip.is_some_and(|clip| clip.is_detail) {
                let word = if own.is_empty() { words.detail } else { &own };
                let letter = view.letter.as_deref().map(clean).unwrap_or_default();
                return format!("{word} {letter}").trim_end().to_owned();
            }
            match letter {
                // The letter is for the other views, which show where the cut is.
                Some(_) if view.solid_timber && !own.is_empty() => own,
                Some(letter) if own.is_empty() => {
                    format!("{} {letter}–{letter}", words.section_view)
                }
                Some(letter) => format!("{own} {letter}–{letter}"),
                None if own.is_empty() => match view.direction {
                    Direction::Front => words.view_front,
                    Direction::Back => words.view_back,
                    Direction::Left => words.view_left,
                    Direction::Right => words.view_right,
                    Direction::Top => words.view_top,
                    Direction::Bottom => words.view_bottom,
                    Direction::Isometric => words.view_isometric,
                    Direction::Free { toward, .. } if toward.z > 0.999 * toward.length() => {
                        words.view_top
                    }
                    Direction::Free { .. } => words.view_free,
                }
                .to_owned(),
                None => own,
            }
        })
        .collect()
}

/// A, B, C and so on for the views that are sections.
fn letters(input: &PlanInput) -> Vec<Option<String>> {
    let views = input.views.iter();
    let given = views.clone().filter_map(|view| view.letter.as_deref());
    let given: Vec<String> = given.map(clean).collect();
    let alphabet = ('A'..='Z').map(String::from);
    let mut free = alphabet.filter(|letter| !given.contains(letter));
    let mut next = || free.next();
    views
        .map(|view| {
            let own = view.letter.as_deref().map(clean);
            // The letter of a detail is not one of a cut, though the view it is from may be cut.
            let is_detail = view.clip.is_some_and(|clip| clip.is_detail);
            let cut = view.cut.filter(|_| !is_detail);
            cut.and_then(|_| own.or_else(&mut next))
        })
        .collect()
}

/// The cuts of views on other sheets, as far as this one shows them.
fn traces_elsewhere(view: &PlanView, picture: &Picture) -> Vec<Trace> {
    let traces = view.traces.iter();
    let traces = traces.filter_map(|(letter, plane)| {
        let key = tidy(&letter.to_lowercase());
        trace_in(picture, key, clean(letter), plane)
    });
    traces.collect()
}

/// Where a cut runs through a picture, if it is seen from its edge there.
fn trace_in(picture: &Picture, key: String, letter: String, plane: &Plane) -> Option<Trace> {
    let viewer = &picture.viewer;
    if plane.normal().dot(viewer.toward).abs() > 1e-6 {
        return None;
    }
    let look = -viewer.flat(plane.normal());
    let at = viewer.flat(plane.origin());
    let reach = look.perp() * 4.0 * ((picture.high - picture.low).length() + at.length());
    crosses(at - reach, at + reach, picture.low, picture.high).then_some(Trace {
        key,
        letter,
        at,
        look,
    })
}

/// The upright and the level lines of the building grid that run through a view.
fn grid(input: &PlanInput, picture: &Picture) -> [Vec<(String, f64)>; 2] {
    let viewer = &picture.viewer;
    let ways = [
        (viewer.right, picture.low.x, picture.high.x),
        (viewer.up, picture.low.y, picture.high.y),
    ];
    ways.map(|(along, low, high)| {
        let lines = input.grid.iter().filter_map(|line| {
            let at = line.plane.origin().dot(along);
            let is_square = line.plane.normal().dot(along).abs() > 1.0 - 1e-9;
            let runs_through = at >= low - 1.0 && at <= high + 1.0;
            (is_square && runs_through).then(|| (clean(&line.name), at))
        });
        let mut lines: Vec<(String, f64)> = lines.collect();
        lines.sort_by(|a, b| a.1.total_cmp(&b.1));
        lines.dedup_by(|a, b| (a.1 - b.1).abs() < 1.0);
        lines
    })
}

/// Says of each piece of a view from where its running values count, if that place is not in it. Not of what somebody hid.
fn said_counting(
    frames: &[Frame<'_>],
    language: Language,
    faces: &Faces,
    how: How<'_>,
) -> Vec<String> {
    let changes = match how {
        How::Fixed(_, edits) => edits.changes,
        _ => &[],
    };
    let is_hidden = |key: &str| {
        let mut hidden = changes.iter().filter(|own| own.is_hidden);
        hidden.any(|own| own.key == key || own.also.iter().any(|own| own == key))
    };
    let pieces = frames.iter().filter(|frame| frame.view.clip.is_some());
    let pieces = pieces.filter(|frame| !is_hidden(&frame.key));
    let said = pieces.filter_map(|frame| {
        // Whether it has such values does not go by the scale.
        let block = Block::new(frame, (1.0, false), language, faces);
        let is_height = frame.zero.is_some() && frame.picture.is_elevation();
        let (level, upright) = match language {
            Language::German => (
                "die Maße unten zählen vom linken Ende der ganzen Ansicht",
                if is_height {
                    "die Höhen links zählen von ±0,00"
                } else {
                    "die Maße links zählen vom unteren Ende der ganzen Ansicht"
                },
            ),
            Language::English => (
                "the values below count from the left end of the whole view",
                if is_height {
                    "the heights at the left count from ±0.00"
                } else {
                    "the values at the left count from the lower end of the whole view"
                },
            ),
        };
        let own = block
            .counts_from_outside()
            .into_iter()
            .zip([(level, "below"), (upright, "left")]);
        let own: Vec<&str> = own
            .filter(|(_, (_, chain))| !is_hidden(&format!("{}/chain/{chain}", frame.key)))
            .filter_map(|(is_out, (own, _))| is_out.then_some(own))
            .collect();
        (!own.is_empty()).then(|| format!("{}: {}.", frame.name, own.join(", ")))
    });
    said.collect()
}

/// The scale that a sheet names in its title block: its own if a view stands at it, otherwise that of the view that is
/// largest on the paper. A detail only counts where there is nothing else, and what is hidden not at all.
fn named_scale(laid: &Laid<'_>, changes: &[ByHand]) -> f64 {
    let is_hidden = |key: &str| {
        let mut own = changes.iter().filter(|own| own.is_hidden);
        own.any(|own| own.key == key)
    };
    let shown = laid
        .blocks
        .iter()
        .filter(|block| !is_hidden(&block.frame.key));
    let is_detail = |block: &&Block<'_>| block.frame.view.clip.is_some_and(|clip| clip.is_detail);
    let (details, mut views): (Vec<&Block<'_>>, Vec<_>) = shown.partition(is_detail);
    if views.is_empty() {
        views = details;
    }
    let scale = |block: &Block<'_>| block.scale * block.frame.zoom;
    let mut largest: Option<(f64, f64)> = None;
    for block in views {
        let own = scale(block);
        if (own - laid.scale).abs() < 1e-6 {
            return laid.scale;
        }
        let room = block.size.x * block.size.y;
        if largest.is_none_or(|(most, _)| room > most) {
            largest = Some((room, own));
        }
    }
    largest.map_or(laid.scale, |(_, own)| own)
}

/// The scales to try, the largest first: that of the sheet and that of its isometric views.
fn scales<'a>(
    input: &'a PlanInput,
    frames: &'a [Frame<'a>],
    how: How<'_>,
) -> impl Iterator<Item = (f64, f64)> + use<'a> {
    let is_isometric = |frame: &&Frame<'_>| frame.view.direction == Direction::Isometric;
    let count = frames.iter().filter(is_isometric).count();
    let mixed = count > 0 && count < frames.len();
    let smallest = frames
        .iter()
        .filter(is_isometric)
        .map(|frame| (frame.picture.high - frame.picture.low).max_element())
        .fold(f64::MAX, f64::min);
    let largest = input.largest_scale.unwrap_or(0.0);
    let usual = SCALES.into_iter().filter(move |main| *main >= largest);
    let (only, usual) = match how {
        How::At(scale) => (Some(scale), None),
        How::Free(_) | How::Fixed(..) => (None, Some(usual)),
    };
    let mains = only.into_iter().chain(usual.into_iter().flatten());
    mains.flat_map(move |main| {
        let others = SCALES
            .into_iter()
            .filter(move |scale| mixed && *scale > main && smallest / scale >= LEAST_PICTURE);
        std::iter::once(main)
            .chain(others)
            .map(move |scale| (main, scale))
    })
}

fn blocks<'a>(
    (frames, bare): (&'a [Frame<'a>], &[bool]),
    (main, isometric): (f64, f64),
    settings: &SheetSettings,
    faces: &Faces,
) -> Vec<Block<'a>> {
    let bare = bare.iter().copied().chain(std::iter::repeat(false));
    let block = |(frame, is_bare): (&'a Frame<'a>, bool)| {
        let is_isometric = frame.view.direction == Direction::Isometric;
        let usual = if is_isometric { isometric } else { main };
        let scale = frame.scale.map_or(usual, |own| own / frame.zoom);
        Block::new(frame, (scale, is_bare), settings.language, faces)
    };
    frames.iter().zip(bare).map(block).collect()
}

/// Sets the views in rows from the top. The answer is the lower left corner of each picture, or
/// `None` if there is not enough room, unless they are forced to have their places anyway.
fn arrange(
    blocks: &[Block<'_>],
    room: DVec2,
    together: Together,
    is_forced: bool,
) -> Option<Vec<DVec2>> {
    if together == Together::Several {
        // The fewest rows that have room, with as many views in each.
        return (1..=blocks.len()).find_map(|count| {
            let rows = blocks.chunks(blocks.len().div_ceil(count));
            let rows: Vec<Vec<&Block<'_>>> = rows.map(|row| row.iter().collect()).collect();
            let foot = |block: &Block<'_>| Some(block.frame.picture.low.y / block.scale);
            placed(&rows, room, (APART, APART), foot, false)
        });
    }
    let mut rows: Vec<Vec<&Block<'_>>> = Vec::new();
    let mut used = f64::MAX;
    for block in blocks {
        if width(block) > room.x && !is_forced {
            return None;
        }
        if used + GAP + width(block) > room.x {
            rows.push(Vec::new());
            used = -GAP;
        }
        used += GAP + width(block);
        rows.last_mut()?.push(block);
    }
    // Equal heights of the building lie on one line of the sheet, if there is room for that.
    [true, false].into_iter().find_map(|level| {
        let foot = |block: &Block<'_>| {
            let picture = block.frame.picture;
            (level && picture.is_elevation()).then_some(picture.low.y / block.scale)
        };
        let mut places = placed(&rows, room, (GAP, 0.0), foot, is_forced)?;
        in_line::line_up(&rows, &mut places, room.x);
        Some(places)
    })
}

/// Shares the room out between the views in these rows. Two of them are at least so far apart as the second of the gaps
/// says; the first is what there has to be room for. `foot` says where a view stands above the line that is level in its
/// row.
fn placed(
    rows: &[Vec<&Block<'_>>],
    room: DVec2,
    (needed_gap, held): (f64, f64),
    foot: impl Fn(&Block<'_>) -> Option<f64>,
    is_forced: bool,
) -> Option<Vec<DVec2>> {
    #[expect(clippy::cast_precision_loss, reason = "at most twelve views")]
    let count = |count: usize| count as f64;
    let filled = |row: &[&Block<'_>]| row.iter().map(|block| width(block)).sum::<f64>();
    let is_too_wide =
        |row: &Vec<&Block<'_>>| filled(row) + needed_gap * count(row.len() - 1) > room.x + 1e-9;
    if !is_forced && rows.iter().any(is_too_wide) {
        return None;
    }
    let lifts: Vec<Vec<f64>> = rows
        .iter()
        .map(|row| {
            let feet = row.iter().filter_map(|block| foot(block));
            let lowest = feet.fold(f64::MAX, f64::min);
            row.iter()
                .map(|block| foot(block).map_or(0.0, |foot| foot - lowest))
                .collect()
        })
        .collect();
    // What each row needs below and above its line.
    let depths: Vec<DVec2> = rows
        .iter()
        .zip(&lifts)
        .map(|(row, lifts)| {
            row.iter()
                .zip(lifts)
                .fold(DVec2::MIN, |depth, (block, lift)| {
                    let below = block.before.y - lift;
                    let above = lift + block.size.y + block.after.y;
                    depth.max(DVec2::new(below, above))
                })
        })
        .collect();
    let needed: f64 = depths.iter().map(|depth| depth.x + depth.y).sum();
    let between = count(rows.len() - 1);
    if !is_forced && needed + needed_gap * between > room.y {
        return None;
    }
    let spare = (room.y - needed - held * between) / count(rows.len() + 1);
    // Without room they begin at the left and at the top and run over the other edges.
    let least = if is_forced { 0.0 } else { f64::MIN };
    let spare = spare.max(least);
    let mut places = Vec::new();
    let mut y = room.y + held;
    for ((row, lifts), depth) in rows.iter().zip(&lifts).zip(&depths) {
        y -= held + spare + depth.y;
        let gap = (room.x - filled(row) - held * count(row.len() - 1)) / count(row.len() + 1);
        let gap = gap.max(least);
        let mut x = -held;
        for (block, lift) in row.iter().zip(lifts) {
            x += held + gap;
            places.push(DVec2::new(x + block.before.x, y + lift));
            x += width(block);
        }
        y -= depth.x;
    }
    Some(places)
}

fn width(block: &Block<'_>) -> f64 {
    block.before.x + block.size.x + block.after.x
}
/// Which title block a plan gets.
fn kind_of(input: &PlanInput, settings: &SheetSettings) -> TitleKind {
    if settings.permit || input.permit.is_some() {
        TitleKind::Permit
    } else {
        TitleKind::Plan
    }
}

/// The number of a plan for a permit, and which one it is of how many.
fn permit_number(sheet: &PermitSheet, words: &Words) -> String {
    let own = clean(&sheet.number);
    match sheet.page {
        None => own,
        Some([at, count]) if own.is_empty() || own == at.to_string() => {
            format!("{at} {} {count}", words.of)
        }
        Some([at, count]) => format!("{own} ({at} {} {count})", words.of),
    }
}

/// Label and text of what only a plan has in its title block.
fn title_value(
    field: &TitleField,
    kind: TitleKind,
    input: &PlanInput,
    parts: &[Placed],
    sheet: &Sheet,
    language: Language,
    words: &Words,
) -> Option<(&'static str, String)> {
    let num = |value: f64| number(value, 1, language);
    Some(match field {
        TitleField::Number => {
            let label = match kind {
                TitleKind::Permit => words.sheet_number,
                TitleKind::Part | TitleKind::Plan => words.number,
            };
            let own = input.permit.as_ref();
            let own = own.map(|own| permit_number(own, words));
            (label, own.unwrap_or_else(|| input.number.clone()))
        }
        TitleField::Content => {
            let own = input.permit.as_ref().map(|own| own.content.clone());
            (words.content, own.unwrap_or_else(|| input.name.clone()))
        }
        TitleField::Name => (words.plan, input.name.clone()),
        TitleField::Count => {
            let (new, old) = input.count();
            (words.parts, title::quantity(new, old, words))
        }
        TitleField::Group => {
            // The group stands there if all parts are of one.
            let mut groups = input.own_parts().map(|part| part.group.as_str());
            let first = groups.next().unwrap_or_default();
            let is_one = groups.all(|group| group == first);
            (words.group, if is_one { first } else { "–" }.to_owned())
        }
        TitleField::Size => {
            // The sizes of a ground plan are in its chains, along the walls and not along the axes.
            let text = if input.without_list {
                "–".to_owned()
            } else {
                whole_size(parts, input.axes).map(num).join(" × ")
            };
            let label = match input.shows {
                Shows::All => words.whole_size,
                Shows::Timbers => words.timber_size,
                Shows::Layers => words.layer_size,
            };
            (label, text)
        }
        TitleField::Weight => {
            let kilograms = |weight: f64| format!("{} kg", num(weight));
            match (input.weight, input.whole_weight) {
                (Some(own), Some(whole)) => (
                    words.drawn_weight,
                    format!("{} / {}", num(own), kilograms(whole)),
                ),
                (own, _) => (
                    words.whole_weight,
                    own.map_or_else(|| "–".to_owned(), kilograms),
                ),
            }
        }
        TitleField::Measures => {
            // One rule for the sheet is only stated if all its views keep to it.
            let flat = |view: &&PlanView| view.direction != Direction::Isometric;
            let all = |wanted: Dimensions| {
                let mut own = input.views.iter().filter(flat).map(|view| view.dimensions);
                own.clone().any(|own| own == wanted)
                    && own.all(|own| {
                        own == wanted || own == Dimensions::Overall || own == Dimensions::None
                    })
            };
            let measures = if all(Dimensions::Axes) {
                words.on_axes
            } else if all(Dimensions::Faces) {
                words.on_faces
            } else if input.figures == Figures::Metres {
                words.in_metres
            } else {
                words.in_mm
            };
            (words.measures, measures.to_owned())
        }
        TitleField::Remark => (words.comment, input.comment.clone()),
        TitleField::Scale => (words.scale, format!("1:{}", num(sheet.scale))),
        TitleField::State => (words.state, sheet.fingerprint.clone()),
        _ => return None,
    })
}
