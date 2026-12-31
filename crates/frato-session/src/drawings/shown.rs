//! How a view of a kept plan is shown: what somebody set for it alone, which piece of it is drawn, and where it is cut.
//! Pieces and cuts hang on a point of a part, as dimensions do, and go along with it.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_1_SQRT_2;

use frato_command::ViewShows;
use frato_drawing::{Clip, Dimensions, Direction, PlanView, Ring, SheetView};
use frato_geom::{DVec2, DVec3};
use frato_timber::{ElementId, Model};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::hold::hold;
use super::in_line::LINES;
use super::seen::Seen;
use super::stored::{Drawing, one_line, source_of};
use crate::doc::Doc;
use crate::tied::{Mirrored, Place, is_near};

type Rest = BTreeMap<String, Value>;

/// Most parts that one view leaves out.
const MOST_PARTS: usize = 100_000;
/// No piece reaches farther than this from the point it hangs on, in mm, and no such point lies farther than some times
/// this from its part. Together that stays within what [`Clip::is_sane`] allows.
const FARTHEST: f64 = 1e6;
/// Within this angle one looks at a part the same way as before.
const SAME_WAY: f64 = std::f64::consts::PI / 180.0;
/// The least width and height of a piece, in mm.
pub(super) const LEAST_PIECE: f64 = 10.0;

/// The dimensions of a view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Measured {
    All,
    Overall,
    None,
}

/// What of a wall a view shows of all that is on its plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Layer {
    Framing,
    Outside,
    Inside,
}

impl Layer {
    /// As the parameter `layers` calls it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Framing => "framing",
            Self::Outside => "outside",
            Self::Inside => "inside",
        }
    }
}

/// What somebody set for one view. What is not said here is as on the whole plan.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Show {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbers: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hatching: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimensions: Option<Measured>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<Layer>,
    /// Parts that are left out here.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub without: BTreeSet<u64>,
    #[serde(flatten)]
    pub rest: Rest,
}

impl Show {
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_sound(&self) -> bool {
        let is_named = (self.name.as_ref()).is_none_or(|name| *name == one_line(name));
        is_named && self.without.len() <= MOST_PARTS
    }
}

/// The piece of a view that is drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Piece {
    /// The point it hangs on.
    pub at: Place,
    /// Its corners as one sees them, to the right and up from there.
    pub low: [f64; 2],
    pub high: [f64; 2],
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub round: bool,
    /// It is a detail of this view, which has a ring around it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
    /// The direction to the viewer in the frame of the part it hangs on, as it was when the piece was chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub looks: Option<[f64; 3]>,
    #[serde(flatten)]
    pub rest: Rest,
}

impl Piece {
    pub fn is_sound(&self) -> bool {
        let is_within = |at: &[f64; 2]| at.iter().all(|own| own.abs() <= FARTHEST);
        let [low, high] = [self.low, self.high].map(DVec2::from_array);
        let looks = self.looks.iter();
        self.at.is_sound()
            && self.at.is_within(5.0 * FARTHEST)
            && looks.into_iter().flatten().all(|own| own.abs() <= 2.0)
            && is_within(&self.low)
            && is_within(&self.high)
            && (high - low).min_element() >= LEAST_PIECE / 2.0
    }

    /// Where it is now. None if its part is gone or stands where nothing can be drawn.
    pub fn now(&self, model: &Model) -> Option<Clip> {
        let clip = Clip {
            at: self.at.now(model)?,
            low: DVec2::from_array(self.low),
            high: DVec2::from_array(self.high),
            is_round: self.round,
            is_detail: self.of.is_some(),
        };
        Some(clip).filter(Clip::is_sane)
    }

    /// Remembers that one looks at its part from here.
    pub fn looked_at_from(&mut self, toward: DVec3, model: &Model) {
        let part = self.at.part().and_then(|id| model.element(id));
        self.looks = part.map(|part| part.frame.vector_to_local(toward).to_array());
    }

    /// The direction from which one looked at its part, as that stands now.
    fn looked_from(&self, model: &Model) -> Option<DVec3> {
        let part = model.element(self.at.part()?)?;
        Some(part.frame.vector_to_world(DVec3::from(self.looks?)))
    }

    /// Whether its part is seen another way now, because the part was turned and the view was not.
    pub fn is_seen_otherwise(&self, toward: DVec3, model: &Model) -> bool {
        let old = self.looked_from(model);
        old.is_some_and(|old| old.normalize_or_zero().dot(toward) < SAME_WAY.cos())
    }

    /// Stays around the same wood if its part is a mirror image now. `is_along` if one looks at it from the mirrored side.
    pub fn mirror(&mut self, by: &Mirrored<'_>, is_along: bool) {
        let Some([_, new]) = self.at.part().and_then(|id| by.part(id)) else {
            return;
        };
        let toward = self.looked_from(by.before);
        self.at.mirror(by);
        let Some(toward) = toward else {
            return;
        };
        let now = if is_along { by.way(toward) } else { toward };
        self.looks = Some(new.frame.vector_to_local(now).to_array());
        if is_along {
            return;
        }
        // Seen from the same side the wood lies the other way round in the picture.
        let up = if toward.z.abs() > SAME_WAY.cos() {
            DVec3::Y
        } else {
            DVec3::Z
        };
        let (right, normal) = (up.cross(toward), by.normal);
        let turned = |low: &mut f64, high: &mut f64| (*low, *high) = (-*high, -*low);
        let ([left, below], [end, above]) = (&mut self.low, &mut self.high);
        if normal.dot(right).abs() > normal.dot(up).abs() {
            turned(left, end);
        } else if normal.dot(up).abs() > normal.dot(toward).abs() {
            turned(below, above);
        }
    }

    pub fn let_go(&mut self, before: &Model, doc: &Doc, parts: impl Iterator<Item = ElementId>) {
        if self.at.is_gone(&doc.model)
            && let Some(at) = self.at.now(before)
        {
            let toward = self.looked_from(before);
            self.at = hold(parts, at, None, &doc.model);
            self.looks = None;
            if let Some(toward) = toward {
                self.looked_at_from(toward, &doc.model);
            }
        }
    }
}

/// Where a section is cut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Cut {
    pub at: Place,
    /// To the viewer, in the frame of the part if it hangs on one.
    toward: [f64; 3],
}

impl Cut {
    pub fn on(at: Place, toward: DVec3, model: &Model) -> Self {
        let part = at.part().and_then(|id| model.element(id));
        let own = part.map_or(toward, |part| part.frame.vector_to_local(toward));
        Self {
            at,
            toward: own.to_array(),
        }
    }

    pub fn is_sound(&self) -> bool {
        self.at.is_sound() && is_near(&self.toward) && DVec3::from(self.toward).length() > 1e-6
    }

    /// The point and the direction to the viewer. None if its part is gone.
    pub fn now(&self, model: &Model) -> Option<(DVec3, DVec3)> {
        let at = self.at.now(model)?;
        let own = DVec3::from(self.toward);
        let toward = match self.at.part() {
            Some(id) => model.element(id)?.frame.vector_to_world(own),
            None => own,
        };
        Some((at, toward))
    }

    /// Whether another side of its part is turned to a viewer in this direction now.
    pub fn is_other_side(&self, toward: DVec3, model: &Model) -> bool {
        let old = self.now(model).map(|(_, old)| old.normalize_or_zero());
        old.is_some_and(|old| old.dot(toward) < FRAC_1_SQRT_2)
    }

    pub fn is_on(&self, by: &Mirrored<'_>) -> bool {
        self.at.part().is_some_and(|id| by.part(id).is_some())
    }

    /// Cuts the same wood as before if its part is a mirror image now, and looks at it from the mirrored side.
    pub fn mirror(&mut self, by: &Mirrored<'_>) {
        let Some([old, new]) = self.at.part().and_then(|id| by.part(id)) else {
            return;
        };
        let toward = old.frame.vector_to_world(DVec3::from(self.toward));
        self.toward = new.frame.vector_to_local(by.way(toward)).to_array();
        self.at.mirror(by);
    }

    pub fn let_go(&mut self, before: &Model, doc: &Doc, parts: impl Iterator<Item = ElementId>) {
        if self.at.is_gone(&doc.model)
            && let Some((at, toward)) = self.now(before)
        {
            let place = hold(parts, at, Some(toward), &doc.model);
            *self = Self::on(place, toward, &doc.model);
        }
    }
}

/// How a view is shown now: what is set for it, with all that hangs on parts where these are.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Dress {
    /// The key of the view in its source.
    pub key: String,
    pub is_away: bool,
    pub letter: Option<String>,
    pub show: Show,
    /// What of a wall is left out here besides the parts that somebody chose.
    pub other_layers: BTreeSet<u64>,
    pub clip: Option<Clip>,
    pub rings: Vec<Ring>,
}

impl Dress {
    /// Puts it on a view. `parts` are those of the plan.
    fn put_on(&self, view: &mut PlanView, parts: &BTreeSet<u64>) {
        let show = &self.show;
        if let Some(name) = &show.name {
            view.name.clone_from(name);
        }
        if self.letter.is_some() {
            view.letter.clone_from(&self.letter);
        }
        view.hidden = show.hidden.unwrap_or(view.hidden);
        view.numbers = show.numbers.unwrap_or(view.numbers);
        view.no_hatching = show.hatching == Some(false);
        if view.direction != Direction::Isometric {
            match show.dimensions {
                Some(Measured::None) => {
                    (view.dimensions, view.marks) = (Dimensions::None, None);
                    // Nobody misses a place where none is wanted.
                    view.placeless.clear();
                    view.pitches.clear();
                }
                Some(Measured::Overall) => {
                    (view.dimensions, view.marks) = (Dimensions::Overall, None);
                    view.placeless.clear();
                }
                // Marks are all that such a view ever has.
                Some(Measured::All) if view.marks.is_none() => view.dimensions = Dimensions::Axes,
                _ => {}
            }
        }
        let out = show.without.union(&self.other_layers);
        view.without = out.filter(|id| parts.contains(id)).copied().collect();
        view.rings.clone_from(&self.rings);
        if let Some(clip) = self.clip {
            *view = std::mem::replace(view, PlanView::new(Direction::Front)).clipped(clip);
        }
    }
}

/// The views of a source as they are shown, without those that were taken away.
pub(super) fn dressed(
    views: &[PlanView],
    dresses: &[Dress],
    parts: &BTreeSet<u64>,
) -> Vec<PlanView> {
    let own = |view: &PlanView| dresses.iter().find(|own| own.key == view.id);
    let shown = views.iter().filter_map(|view| {
        let mut view = view.clone();
        if let Some(own) = own(&view) {
            if own.is_away {
                return None;
            }
            own.put_on(&mut view, parts);
        }
        Some(view)
    });
    shown.collect()
}

/// How a view of a plan is shown now, for the window.
pub(super) fn told(
    key: &str,
    drawing: &Drawing,
    (seen, stands): (&Seen, &[SheetView]),
    doc: &Doc,
) -> ViewShows {
    if drawing.part_shown().is_some() {
        return ViewShows {
            is_flat: seen.planes().iter().any(|(own, ..)| own == key),
            is_part: true,
            dimensions: "all",
            ..ViewShows::default()
        };
    }
    let (source, own) = source_of(key);
    let input = seen.input_of(source);
    let keys = input.map(|input| input.keys()).unwrap_or_default();
    let views = input.into_iter().flat_map(|input| &input.views);
    let mut views = keys.into_iter().zip(views);
    let Some((_, view)) = views.find(|(key, _)| key == own) else {
        return ViewShows::default();
    };
    let placed = drawing.view(key);
    let is_isometric = view.direction == Direction::Isometric;
    let has_layers = || {
        let mut layers = doc.constructions.iter().flat_map(|own| own.cladding());
        layers.next().is_some()
    };
    let layers = seen.layers_of(source).filter(|own| {
        // Of the first source only the plan itself says what it is made of.
        (source > 1 || *own == "all") && has_layers()
    });
    let chosen = placed.and_then(|own| own.show.layers);
    let layers = layers.map(|layers| chosen.map_or(layers, Layer::key));
    ViewShows {
        is_flat: !is_isometric,
        is_part: false,
        is_piece: view.clip.is_some(),
        is_detail: placed.is_some_and(|own| own.is_detail()),
        is_cut: view.cut.is_some(),
        hidden: view.hidden,
        numbers: view.numbers,
        hatching: !view.no_hatching,
        dimensions: match view.dimensions {
            _ if is_isometric => "none",
            _ if view.marks.is_some() => "all",
            Dimensions::None => "none",
            Dimensions::Overall => "overall",
            Dimensions::Axes | Dimensions::Faces => "all",
        },
        layers: layers.unwrap_or_default(),
        left_out: placed.map_or(0, |own| own.show.without.len()),
        held_by: LINES.map(|line| Some(drawing.leader(key, line, stands)).filter(|own| own != key)),
    }
}
