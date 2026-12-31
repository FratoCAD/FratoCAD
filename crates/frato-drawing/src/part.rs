//! The sheet of a part in two steps: what is seen of it, and how that stands on the paper. A sheet that somebody arranged
//! keeps its scale, its breaks and the places of its views, whatever becomes of the part.

use std::sync::{Arc, OnceLock};

use frato_geom::DVec2;

use crate::body::Body;
use crate::error::{DrawingError, Result};
use crate::hidden::{Budget, Stroke, Viewer};
use crate::layout::{self, Named, SheetSettings};
use crate::plan::{Arrangement, PutThere};
use crate::row::{MAX_SIZE, PartRow};
use crate::sheet::{Language, Sheet};
use crate::strip;
use crate::things::{ByHand, SheetView};
use crate::view::{Scene, Side, View};
use crate::words::Words;

/// The key of the small picture.
pub(crate) const PICTURE: &str = "picture";
/// Most breaks of an arrangement. A timber has at most one between two cuts.
const MOST_BREAKS: usize = 4096;
/// Most views: four sides, two ends and the picture.
const MOST_PLACES: usize = 7;

/// How the lengths of the sides are written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LengthRows {
    /// Above and below a side, in two rows of upright texts where one does not do.
    #[default]
    Full,
    /// Above and below, in one row.
    One,
    /// Only below, in one row.
    Below,
}

/// How the views of a part stand on a sheet. A sheet that was drawn says it in [`Sheet::part`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartArrangement {
    /// The scale of the sheet, the height of its title block and the places of the sides (`side-1` to `side-4`), of the ends
    /// (`end-start`, `end-end`) and of the small picture (`picture`). Views that it does not have are left out, and the sheet
    /// says so.
    pub sheet: Arrangement,
    /// The size of the small picture. It is drawn as large as this allows.
    pub picture: DVec2,
    pub rows: LengthRows,
    /// The stretches that are left out of the length, from where to where on the axis of the timber, which
    /// does not begin with the part: [`PartRow::begins`]. If something is cut there now, a break gives way.
    pub breaks: Vec<(f64, f64)>,
}

impl PartArrangement {
    fn check(&self) -> Result<()> {
        self.sheet.check()?;
        let is_length = |value: f64| value.abs() <= MAX_SIZE;
        let is_size =
            self.picture.cmpge(DVec2::ZERO).all() && self.picture.max_element() <= MAX_SIZE;
        let mut last = f64::NEG_INFINITY;
        let is_risen = self.breaks.iter().all(|(from, to)| {
            let is_next = last <= *from && from < to && is_length(*from) && is_length(*to);
            last = *to;
            is_next
        });
        if !is_size || self.sheet.views.len() > MOST_PLACES {
            Err(DrawingError::BadPlan("views"))
        } else if !is_risen || self.breaks.len() > MOST_BREAKS {
            Err(DrawingError::BadPlan("breaks"))
        } else {
            Ok(())
        }
    }
}

/// How a sheet comes to the places of its views.
#[derive(Clone, Copy)]
pub(crate) enum How<'a> {
    /// By itself.
    Free,
    /// With what was changed and put there by hand.
    Kept(&'a PartArrangement, &'a [ByHand], Option<&'a PutThere<'a>>),
    /// By itself, at this scale.
    At(f64),
}

impl<'a> How<'a> {
    pub(crate) fn kept(self) -> Option<&'a PartArrangement> {
        match self {
            Self::Free | Self::At(_) => None,
            Self::Kept(own, ..) => Some(own),
        }
    }

    pub(crate) fn changes(self) -> &'a [ByHand] {
        match self {
            Self::Free | Self::At(_) => &[],
            Self::Kept(_, changes, _) => changes,
        }
    }

    pub(crate) fn put_there(self) -> Option<&'a PutThere<'a>> {
        match self {
            Self::Free | Self::At(_) => None,
            Self::Kept(_, _, put) => put,
        }
    }
}

/// The view of an end.
pub(crate) struct End {
    pub(crate) key: &'static str,
    pub(crate) name: &'static str,
    pub(crate) view: View,
}

/// What is seen of a part from all sides.
pub(crate) struct Seen {
    pub(crate) body: Body,
    pub(crate) words: Words,
    pub(crate) language: Language,
    pub(crate) sides: Vec<Named>,
    pub(crate) ends: Vec<End>,
    /// The lines of the small picture, once a sheet has room for it.
    picture: OnceLock<Result<Vec<Stroke>>>,
    budget: Budget,
}

impl Seen {
    pub(crate) fn new(row: &PartRow, language: Language) -> Result<Self> {
        row.check()?;
        let words = Words::of(language);
        let mut budget = Budget::new();
        let blank = &row.blank;
        let body = Body::new(blank, &row.mesh, &row.features, &row.made_by, &mut budget)?;
        let scene = Scene::new(row, &body, &words, language, &mut budget)?;
        let sides = layout::side_views(&scene, &mut budget)?;
        let mut ends = Vec::new();
        for (side, key, name) in [
            (Side::Left, "end-start", words.left_end),
            (Side::Right, "end-end", words.right_end),
        ] {
            if scene.end_view_needed(side) {
                let view = scene.view(side, &mut budget)?;
                ends.push(End { key, name, view });
            }
        }
        Ok(Self {
            sides,
            ends,
            picture: OnceLock::new(),
            budget,
            language,
            body,
            words,
        })
    }

    /// The keys and the names of the sides and the ends, and what is seen there.
    fn views(&self) -> impl Iterator<Item = (&'static str, &'static str, &View)> {
        let sides = self.sides.iter().map(Named::seen);
        sides.chain(self.ends.iter().map(|end| (end.key, end.name, &end.view)))
    }

    pub(crate) fn picture(&self, row: &PartRow) -> Result<&[Stroke]> {
        let draw = || strip::picture(&self.body, &row.mesh, &mut self.budget.again());
        let strokes = self.picture.get_or_init(draw);
        strokes.as_deref().map_err(Clone::clone)
    }

    pub(crate) fn sheet(
        &self,
        row: &PartRow,
        settings: &SheetSettings,
        how: How<'_>,
    ) -> Result<Sheet> {
        let begins = row.begins;
        let shifted = |breaks: &[(f64, f64)], by: f64| -> Vec<(f64, f64)> {
            let all = breaks.iter().map(|(from, to)| (from + by, to + by));
            all.collect()
        };
        // Here the part begins at 0, outside of here on the axis of its timber.
        let own = how.kept().map(|own| PartArrangement {
            breaks: shifted(&own.breaks, -begins),
            ..own.clone()
        });
        let moved = match (&own, how) {
            (Some(own), How::Kept(_, changes, put)) => How::Kept(own, changes, put),
            _ => how,
        };
        let mut sheet = layout::sheet(row, self, settings, moved)?;
        sheet.opened = shifted(&sheet.opened, begins);
        sheet.passed = shifted(&sheet.passed, begins);
        if let Some(own) = how.kept() {
            sheet.part = Some(own.clone());
        } else if let Some(own) = &mut sheet.part {
            own.breaks = shifted(&own.breaks, begins);
        }
        for view in &mut sheet.views {
            view.origin.x += begins;
        }
        Ok(sheet)
    }
}

/// What is seen of a part. That is most of the work for its sheet, and it stays the same however the sheet is arranged.
pub struct SeenPart {
    row: Arc<PartRow>,
    seen: Seen,
}

impl SeenPart {
    /// `language` is that of the sheets to come: some texts belong to the views.
    pub fn new(row: Arc<PartRow>, language: Language) -> Result<Self> {
        let seen = Seen::new(&row, language)?;
        Ok(Self { row, seen })
    }

    /// The sheet as it comes by itself, the same as from [`part_sheet`]. Its language is the one of the views.
    pub fn sheet(&self, settings: &SheetSettings) -> Result<Sheet> {
        self.seen
            .sheet(&self.row, &self.settings(settings), How::Free)
    }

    /// The same at this scale and no other, or none if there is no room for it.
    pub fn at_scale(&self, settings: &SheetSettings, scale: f64) -> Result<Sheet> {
        let how = How::At(scale);
        self.seen.sheet(&self.row, &self.settings(settings), how)
    }

    /// The one that is known already if it is of the same part.
    pub(crate) fn again(
        known: Option<&Arc<Self>>,
        row: &Arc<PartRow>,
        language: Language,
    ) -> Result<Arc<Self>> {
        let is_same = |own: &&Arc<Self>| {
            let is_row = Arc::ptr_eq(&own.row, row) || own.row == *row;
            is_row && own.seen.language == language
        };
        match known.filter(is_same) {
            Some(own) => Ok(Arc::clone(own)),
            None => Self::new(Arc::clone(row), language).map(Arc::new),
        }
    }

    pub(crate) fn begins(&self) -> f64 {
        self.row.begins
    }

    /// What a side or an end is called. None for one that says nothing.
    pub(crate) fn name_of(&self, key: &str) -> Option<&'static str> {
        let mut views = self.seen.views();
        views.find(|own| own.0 == key).map(|own| own.1)
    }

    /// The key and the name of the small picture.
    pub(crate) fn picture_name(&self) -> (String, String) {
        (PICTURE.to_owned(), self.seen.words.picture.to_owned())
    }

    /// Its views as [`WholePlan::stands`](crate::WholePlan::stands) has those of a plan, in the frame of its row. The small
    /// picture has no size: how large it is belongs to its sheet.
    pub(crate) fn stands(&self) -> Vec<SheetView> {
        let views = self.seen.views().map(|(key, name, view)| {
            let viewer = view.side.viewer();
            stand((key, name), (view.low, view.high), &viewer)
        });
        let (words, viewer) = (&self.seen.words, strip::picture_viewer());
        let picture = stand(
            (PICTURE, words.picture),
            (DVec2::ZERO, DVec2::ZERO),
            &viewer,
        );
        views.chain([picture]).collect()
    }

    /// The sheet with every view at its place, and with what was changed by hand. [`Sheet::things`] says what can be
    /// changed, and [`Sheet::asleep`] which changes found nothing. Unless `settings` say how the paper lies, it is landscape.
    pub fn arranged(
        &self,
        settings: &SheetSettings,
        arrangement: &PartArrangement,
        changes: &[ByHand],
    ) -> Result<Sheet> {
        self.arranged_with(settings, arrangement, changes, None)
    }

    /// The same with what somebody put there.
    pub(crate) fn arranged_with(
        &self,
        settings: &SheetSettings,
        arrangement: &PartArrangement,
        changes: &[ByHand],
        put: Option<&PutThere<'_>>,
    ) -> Result<Sheet> {
        arrangement.check()?;
        // Comparisons with what is no number are false, while the larger of it and another one can be the other one.
        let is_near = |by: DVec2| by.abs().cmple(DVec2::splat(MAX_SIZE)).all();
        if !changes.iter().all(|change| is_near(change.by)) {
            return Err(DrawingError::BadPlan("changes"));
        }
        let how = How::Kept(arrangement, changes, put);
        self.seen.sheet(&self.row, &self.settings(settings), how)
    }

    fn settings(&self, settings: &SheetSettings) -> SheetSettings {
        SheetSettings {
            language: self.seen.language,
            ..settings.clone()
        }
    }
}

/// A view as if its picture lay on a paper at full size.
fn stand((key, name): (&str, &str), (low, high): (DVec2, DVec2), viewer: &Viewer) -> SheetView {
    SheetView {
        key: key.to_owned(),
        name: name.to_owned(),
        scale: 1.0,
        low,
        high,
        origin: viewer.right * low.x + viewer.up * low.y,
        right: viewer.right,
        up: viewer.up,
        is_bare: false,
        pieces: Vec::new(),
    }
}

/// Draws one part with all its sides, dimensions and a title block.
pub fn part_sheet(row: &PartRow, settings: &SheetSettings) -> Result<Sheet> {
    Seen::new(row, settings.language)?.sheet(row, settings, How::Free)
}
