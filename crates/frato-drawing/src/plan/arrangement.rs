//! A sheet whose views keep their places and scales, whatever becomes of the parts.

use frato_geom::DVec2;

use crate::error::{DrawingError, Result};
use crate::sheet::Sheet;
use crate::things::{Clash, Thing, ThingKind};

/// The scales that can be asked for, as the number behind `1:`.
const SCALE: std::ops::RangeInclusive<f64> = 1.0..=1000.0;
/// No view stands farther than this from the corner of its paper, in mm.
const FARTHEST: f64 = 10_000.0;
/// What reaches this far beyond a line is over it.
const OVER: f64 = 0.5;
/// As far as this the sides of a part may reach over each other, in mm of paper.
const INTO_GAP: f64 = 3.0;

/// Where the views of a plan stand.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Arrangement {
    /// The scale of the sheet, 1 to this number.
    pub scale: f64,
    /// The height that the title block and the part list may take, from the frame up.
    pub foot: f64,
    /// In the order in which they are drawn. A view that is not among them is left out.
    pub views: Vec<ViewPlace>,
}

/// The place of one view.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewPlace {
    /// As in [`SheetView::key`](crate::SheetView::key).
    pub key: String,
    /// The lower left corner of its picture on the paper, without its dimensions.
    pub at: DVec2,
    /// If it is not that of the sheet.
    pub scale: Option<f64>,
    /// As in [`SheetView::is_bare`](crate::SheetView::is_bare).
    pub is_bare: bool,
}

impl Arrangement {
    /// The one that a sheet was drawn with.
    pub fn of(sheet: &Sheet) -> Self {
        let views = sheet.views.iter().map(|view| ViewPlace {
            key: view.key.clone(),
            at: view.low,
            scale: ((view.scale - sheet.scale).abs() > 1e-6).then_some(view.scale),
            is_bare: view.is_bare,
        });
        Self {
            scale: sheet.scale,
            foot: sheet.foot,
            views: views.collect(),
        }
    }

    /// The same with another scale of the sheet. Every view keeps the one it is drawn at.
    pub fn on_scale(mut self, scale: f64) -> Self {
        for view in &mut self.views {
            let drawn = view.scale.unwrap_or(self.scale);
            view.scale = ((drawn - scale).abs() > 1e-6).then_some(drawn);
        }
        self.scale = scale;
        self
    }

    /// The place of the view with this key.
    pub fn view(&self, key: &str) -> Option<&ViewPlace> {
        self.views.iter().find(|view| view.key == key)
    }

    pub(crate) fn check(&self) -> Result<()> {
        let mut scales = self.views.iter().filter_map(|view| view.scale);
        if !SCALE.contains(&self.scale) || !scales.all(|scale| SCALE.contains(&scale)) {
            return Err(DrawingError::BadPlan("scale"));
        }
        // Comparisons with what is no number are false.
        let is_near = |at: DVec2| at.abs().cmple(DVec2::splat(FARTHEST)).all();
        let is_foot = (0.0..=FARTHEST).contains(&self.foot);
        if is_foot && self.views.iter().all(|view| is_near(view.at)) {
            Ok(())
        } else {
            Err(DrawingError::BadPlan("views"))
        }
    }
}

/// Looks which views were put into each other's way, over the frame from `low` to `high`, or into the strip with the
/// title block, whose upper left corner is `foot`.
pub(crate) fn find_clashes(sheet: &mut Sheet, [low, high, foot]: [DVec2; 3]) {
    let views = sheet.things.iter().enumerate();
    let views: Vec<(usize, &Thing)> = views
        .filter(|(_, thing)| thing.kind == ThingKind::View && !thing.is_hidden)
        .collect();
    let mut found = Vec::new();
    // Numbers and notes stand where there is room. Two views that share it are not in each other's way.
    let is_loose = |kind: ThingKind| {
        matches!(
            kind,
            ThingKind::Number
                | ThingKind::Note
                | ThingKind::SpotText
                | ThingKind::Bore
                | ThingKind::Fastening
        )
    };
    // So do the angles on the sheet of a part, the heights beside its recesses and the names of its sides, which stand
    // close together: axes and the lines of a break reach into the gap between them.
    let is_of_part = sheet.part.is_some();
    let is_beside = |thing: &Thing| {
        let is_beside = matches!(thing.kind, ThingKind::Slope | ThingKind::Name);
        is_of_part && (is_beside || thing.key.contains("/heights/"))
    };
    let allowed = if is_of_part { INTO_GAP } else { OVER };
    // What somebody put there does not count: it stands where that somebody wants it.
    let is_put = |thing: &Thing| thing.key.starts_with("own/");
    let of_view = |index: usize| {
        let own = sheet.things.iter().filter(move |thing| {
            let within = thing.within.and_then(|within| usize::try_from(within).ok());
            within == Some(index) && !thing.is_hidden
        });
        own.filter(|thing| thing.low != thing.high)
    };
    let around = |boxes: &mut dyn Iterator<Item = &Thing>| {
        let boxes = boxes.map(|thing| (thing.low, thing.high));
        boxes.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    };
    let core = |index: usize| {
        around(
            &mut of_view(index)
                .filter(|thing| !is_loose(thing.kind) && !is_beside(thing) && !is_put(thing)),
        )
    };
    let whole = |index: usize, view: &Thing| {
        let without = || around(&mut of_view(index).filter(|thing| !is_put(thing)));
        let has_more = of_view(index).any(is_put);
        let own = has_more.then(without).flatten();
        own.unwrap_or((view.low, view.high))
    };
    let overlap = |a: (DVec2, DVec2), b: (DVec2, DVec2)| {
        let (low, high) = (a.0.max(b.0), a.1.min(b.1));
        (high - low).cmpgt(DVec2::splat(allowed)).all()
    };
    let cores: Vec<Option<(DVec2, DVec2)>> = views.iter().map(|(index, _)| core(*index)).collect();
    for (number, (index, view)) in views.iter().enumerate() {
        let place = view_number(sheet, &view.key);
        let ends = whole(*index, view);
        let is_over = ends.0.cmplt(low - OVER).any() || ends.1.cmpgt(high + OVER).any();
        if is_over {
            found.push(Clash::OverEdge(place));
        }
        let Some(own) = cores.get(number).copied().flatten() else {
            continue;
        };
        if overlap(own, (DVec2::new(foot.x, low.y), DVec2::new(high.x, foot.y))) {
            found.push(Clash::OverTitle(place));
        }
        let later = views.iter().zip(&cores).skip(number + 1);
        for ((_, other), theirs) in later {
            if theirs.is_some_and(|theirs| overlap(own, theirs)) {
                found.push(Clash::Overlap(place, view_number(sheet, &other.key)));
            }
        }
    }
    sheet.clashes = found;
}

fn view_number(sheet: &Sheet, key: &str) -> usize {
    let mut views = sheet.views.iter();
    views.position(|view| view.key == key).unwrap_or_default()
}
