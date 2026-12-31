//! A plan whose views come from several sources: each has parts and views of its own, and all stand on one sheet with
//! one title block. The first one says what the sheet is about, and its part list is that of the sheet.

use std::collections::BTreeMap;

use frato_geom::DVec2;

use super::arrangement::Arrangement;
use super::clip::tidy_path;
use super::fasteners::{AllTold, FastenerGaps, FastenersMeasured};
use super::input::{Direction, MAX_VIEWS, PlanInput, PlanView};
use super::of_part::OfPart;
use super::{
    Edits, Frame, How, SCALES, SeenPlan, SheetHead, Together, drawn_on, edits_of, frames,
    looks_alike, remarks_of, trace_in, zoom_of,
};
use crate::error::{DrawingError, Result};
use crate::fingerprint::Fnv;
use crate::layout::SheetSettings;
use crate::part::PartArrangement;
use crate::sheet::{Orientation, Sheet};
use crate::things::SheetView;

/// One source of a plan.
#[derive(Clone, Copy)]
pub struct PlanSource<'a> {
    /// What the keys of its views begin with, such as `s2/`. The first one has none.
    pub prefix: &'a str,
    pub seen: &'a SeenPlan,
}

/// The sources of a plan together.
#[derive(Clone, Copy)]
pub struct WholePlan<'a> {
    sources: &'a [PlanSource<'a>],
    /// The views that are to be drawn by their keys, and their scales if they have one of their own. Without it all.
    only: Option<&'a [(String, Option<f64>)]>,
    /// The sources are equals that share the sheet, and this stands in its title block.
    head: Option<&'a SheetHead>,
    /// Stands in the title block instead of the number of the first source.
    number: Option<&'a str>,
}

/// The short hash of all that a plan with these sources shows. That of a single one is its own.
pub fn plan_state<'a>(inputs: impl IntoIterator<Item = &'a PlanInput>) -> String {
    let mut states: Vec<String> = inputs.into_iter().map(PlanInput::fingerprint).collect();
    if let [_] = states.as_slice() {
        return states.pop().unwrap_or_default();
    }
    hash_of(&states)
}

/// That of a sheet that is right as long as every plan on it is.
fn state_of_all<'a>(inputs: impl Iterator<Item = &'a PlanInput>) -> String {
    let states: Vec<String> = inputs.map(PlanInput::fingerprint).collect();
    hash_of(&states)
}

fn hash_of(states: &[String]) -> String {
    let mut hash = Fnv::default();
    for state in states {
        hash.text(state);
    }
    hash.finish()
}

impl<'a> WholePlan<'a> {
    pub fn new(sources: &'a [PlanSource<'a>]) -> Self {
        Self {
            sources,
            only: None,
            head: None,
            number: None,
        }
    }

    /// The sheet is about none of its sources more than about another, as with the plans of a building permit. What
    /// stands on it once is asked of all of them, and it has no part list.
    pub fn headed(self, head: &'a SheetHead) -> Self {
        let head = Some(head);
        Self { head, ..self }
    }

    /// The sheet has this number.
    pub fn numbered(self, number: &'a str) -> Self {
        let number = Some(number);
        Self { number, ..self }
    }

    /// Only these of its views, each with its own scale if it has one.
    pub fn only(self, views: &'a [(String, Option<f64>)]) -> Self {
        let only = Some(views);
        Self { only, ..self }
    }

    /// The keys and the names of the views that show something.
    pub fn views(&self) -> Vec<(String, String)> {
        let sources = self.sources.iter();
        let views = sources.flat_map(|own| {
            let views = own.seen.views().into_iter();
            views.map(|(key, name)| (format!("{}{key}", own.prefix), name))
        });
        views.collect()
    }

    /// Each view that shows something as if its picture lay on a paper at full size: `low` and `high` are its corners as
    /// one sees them.
    pub fn stands(&self) -> Vec<SheetView> {
        let sources = self.sources.iter();
        let views = sources.flat_map(|own| {
            if let Some(part) = own.seen.of_part() {
                return part.stands();
            }
            let frames = frames(&own.seen.input, &own.seen.looks).into_iter();
            let stands = frames.map(|frame| {
                let (picture, viewer) = (frame.picture, &frame.picture.viewer);
                let (low, high) = (picture.low, picture.high);
                SheetView {
                    key: format!("{}{}", own.prefix, frame.key),
                    name: frame.name,
                    scale: 1.0,
                    low,
                    high,
                    origin: viewer.right * low.x + viewer.up * low.y,
                    right: viewer.right,
                    up: viewer.up,
                    is_bare: false,
                    pieces: Vec::new(),
                }
            });
            stands.collect()
        });
        views.collect()
    }

    pub fn largest_scale(&self) -> Option<f64> {
        if self.head.is_none() {
            return self.sources.first()?.seen.largest_scale();
        }
        let scales = self.sources.iter().map(|own| own.seen.largest_scale());
        scales.flatten().max_by(f64::total_cmp)
    }

    /// What the sheet as a whole says, if that is not what the first source says.
    fn sheet_input(&self) -> Option<PlanInput> {
        let inputs = || self.sources.iter().map(|own| own.seen.input.as_ref());
        let first = inputs().next()?;
        let Some(head) = self.head else {
            return self.number.map(|number| PlanInput {
                number: number.to_owned(),
                ..first.clone()
            });
        };
        // Something that somebody added says nothing of the letters and the figures.
        let of_permit = inputs().find(|own| own.permit.is_some());
        let first = of_permit.unwrap_or(first);
        Some(PlanInput {
            number: head.number.clone(),
            name: head.name.clone(),
            permit: head.permit.clone(),
            remarks: remarks_of(inputs()),
            shortened: inputs().any(|own| own.shortened),
            largest_scale: self.largest_scale(),
            without_list: true,
            text: first.text,
            figures: first.figures,
            ..PlanInput::default()
        })
    }

    /// What all views together do not say of the fasteners.
    pub fn fastener_gaps(&self) -> FastenerGaps {
        let mut all = AllTold::default();
        let (mut lengths, mut is_measured) = (BTreeMap::new(), false);
        for source in self.sources {
            let seen = source.seen;
            let of = &seen.input.fasteners;
            is_measured |= of.measured != FastenersMeasured::No;
            for look in &seen.looks {
                all.add(of, &look.picture.told);
            }
            let timbers = seen.parts.iter().filter(|placed| !placed.is_panel());
            lengths.extend(timbers.map(|placed| (placed.part.id, placed.part.frame.x())));
        }
        all.gaps(is_measured, &lengths)
    }

    /// The sheet of a part, if it is one. That has one source.
    fn of_part(&self) -> Option<OfPart<'a>> {
        self.sources.first()?.seen.of_part()
    }

    /// Draws it on this paper, its views laid out anew at the largest scale that has room. The sheet of a part has all its
    /// views then.
    pub fn on(&self, settings: &SheetSettings) -> Result<Sheet> {
        if let Some(part) = self.of_part() {
            return part.on(settings);
        }
        let largest = self.largest_scale().unwrap_or_default();
        let largest = SCALES.into_iter().find(|scale| *scale >= largest);
        let may_gain = |sheet: &Sheet| largest.is_some_and(|scale| sheet.scale > scale);
        let together = match self.head {
            Some(_) => Together::Several,
            None => Together::One,
        };
        settings.drawn(may_gain, |settings| {
            self.draw(settings, How::Free(together))
        })
    }

    /// Draws it with its views laid out anew at this scale. Without room they run over the edge, but the sheet of a part
    /// is not drawn then.
    pub fn at_scale(&self, settings: &SheetSettings, scale: f64) -> Result<Sheet> {
        if !(scale.is_finite() && scale > 0.0) {
            return Err(DrawingError::BadPlan("scale"));
        }
        if let Some(part) = self.of_part() {
            return part.at_scale(settings, scale);
        }
        let drawn = |orientation: Orientation| {
            let settings = SheetSettings {
                orientation,
                ..settings.clone()
            };
            self.draw(&settings, How::At(scale))
        };
        if settings.orientation != Orientation::Auto {
            return drawn(settings.orientation);
        }
        let landscape = drawn(Orientation::Landscape)?;
        if landscape.clashes.is_empty() {
            return Ok(landscape);
        }
        let upright = drawn(Orientation::Upright)?;
        Ok(if upright.clashes.len() < landscape.clashes.len() {
            upright
        } else {
            landscape
        })
    }

    /// Draws it with every view at its place, and with what was done by hand. Views that the arrangement does not have
    /// are left out.
    pub fn arranged(
        &self,
        settings: &SheetSettings,
        arrangement: &Arrangement,
        edits: &Edits<'_>,
    ) -> Result<Sheet> {
        arrangement.check()?;
        self.draw(settings, How::Fixed(arrangement, edits))
    }

    /// The same for the sheet of a part, which keeps more than the places of its views. If nothing of the part is left it
    /// is a sheet without a view.
    pub fn arranged_part(
        &self,
        settings: &SheetSettings,
        arrangement: &PartArrangement,
        edits: &Edits<'_>,
    ) -> Result<Sheet> {
        match self.of_part() {
            Some(part) => part.arranged(settings, arrangement, edits),
            None => self.arranged(settings, &arrangement.sheet, edits),
        }
    }

    fn draw(&self, settings: &SheetSettings, how: How<'_>) -> Result<Sheet> {
        let first = self.sources.first().ok_or(DrawingError::BadPlan("views"))?;
        let first = first.seen;
        let own_input = self.sheet_input();
        let input = own_input.as_ref().unwrap_or(&first.input);
        let mut all: Vec<Frame<'_>> = Vec::new();
        for source in self.sources {
            for mut frame in frames(&source.seen.input, &source.seen.looks) {
                frame.key.insert_str(0, source.prefix);
                let is_out = |own: &Arrangement| own.view(&frame.key).is_none();
                if self.only.is_none() && matches!(how, How::Fixed(own, _) if is_out(own)) {
                    continue;
                }
                if let How::Fixed(_, edits) = how {
                    frame.writing = edits.writing;
                    frame.parts = &source.seen.parts;
                    frame.edits = edits_of(&frame.key, frame.picture, edits.changes);
                }
                // The letters of a sheet have one height.
                frame.zoom = zoom_of(input);
                frame.plain_letters = input.text.is_some();
                all.push(frame);
            }
        }
        // Where the views are cut that are left out here takes room in the others all the same.
        show_cuts(&mut all);
        if let Some(only) = self.only {
            all.retain_mut(|frame| {
                let own = only.iter().find(|(key, _)| *key == frame.key);
                own.map(|(_, scale)| frame.scale = *scale).is_some()
            });
        }
        if all.len() > MAX_VIEWS {
            return Err(DrawingError::Limit("views"));
        }
        if all.is_empty() && !matches!(how, How::Fixed(..)) {
            return Err(DrawingError::BadPlan("views"));
        }
        let inputs = self.sources.iter().map(|own| own.seen.input().as_ref());
        let (parts, state) = match self.head {
            Some(_) => ([].as_slice(), state_of_all(inputs)),
            None => (first.parts.as_slice(), plan_state(inputs)),
        };
        let drawn = (parts, all.as_slice(), state.as_str());
        drawn_on(input, drawn, &first.budget, settings, how)
    }

    /// The part that is seen at a place of a sheet, by [`PlanPart::id`](super::PlanPart::id), in one of its views.
    pub fn part_at(&self, view: &SheetView, place: DVec2) -> Result<Option<u64>> {
        // The first source has no prefix, so that every key would begin with it.
        for source in self.sources.iter().rev() {
            if let Some(key) = view.key.strip_prefix(source.prefix) {
                let key = key.to_owned();
                let view = SheetView {
                    key,
                    ..view.clone()
                };
                return source.seen.part_at(&view, place);
            }
        }
        Ok(None)
    }
}

/// Puts into each view where the others are cut. A detail shows how something is made and not where a section goes. The plans
/// of a building permit show no cuts of each other but those that they say themselves.
pub(super) fn show_cuts(frames: &mut [Frame<'_>]) {
    let cuts = frames.iter().filter_map(|frame| {
        let letter = frame.letter.clone()?;
        Some((
            frame.key.clone(),
            letter,
            frame.view.cut?.plane,
            frame.input,
        ))
    });
    let cuts: Vec<_> = cuts.collect();
    for frame in frames {
        let is_detail = frame.view.clip.is_some_and(|clip| clip.is_detail);
        if is_detail || frame.view.direction == Direction::Isometric {
            continue;
        }
        let is_apart = |input: &PlanInput| {
            !std::ptr::eq(input, frame.input)
                && input.permit.is_some()
                && frame.input.permit.is_some()
        };
        let others = cuts.iter();
        let others = others.filter(|(key, .., input)| *key != frame.key && !is_apart(input));
        let found = others.filter_map(|(key, letter, plane, _)| {
            trace_in(frame.picture, tidy_path(key), letter.clone(), plane)
        });
        let found: Vec<_> = found.collect();
        // Those on other sheets come last.
        frame.traces.splice(0..0, found);
    }
}

/// Whether the parts look the same in two views, whatever is written beside them.
pub(super) fn is_same_look(one: &PlanView, other: &PlanView) -> bool {
    looks_alike(one) == looks_alike(other)
}
