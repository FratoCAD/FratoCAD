//! One picture of the part with everything that is dimensioned in it, still in model millimetres
//! and without a scale.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::{DVec2, DVec3};

use crate::body::{Body, Bore, Corner, Group, Mark as Mark3, has_face};
use crate::error::Result;
use crate::hidden::{Budget, Stroke, Surface, Viewer};
use crate::names::{self, Names, Source, face_key, mark_key, several};
use crate::recess::Level;
use crate::repeat::{self, Shown};
use crate::row::{Blank, MadeBy, OnCurve, PartRow, SAME, ends_in};
use crate::sheet::Language;
use crate::things::{Named, ThingKind};
use crate::words::{Words, clean, number};

/// Values closer than this get one dimension.
pub(crate) const ONE_VALUE: f64 = 0.05;

/// So many of the other recesses in a row lend their names to a place of the first one.
const MOST_ALIKE: usize = 15;

/// The ends of the edges of a recess, and its least and its greatest depth.
type OwnRecess = (Vec<DVec3>, (f64, f64));

/// The sides of a part. A beam lies with its reference corner at the lower left of the front;
/// front, top, back and bottom follow when it is rolled towards the reader, so the left end stays
/// on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Front,
    Top,
    Back,
    Bottom,
    Left,
    Right,
}

impl Side {
    pub(crate) fn viewer(self) -> Viewer {
        let (right, up) = match self {
            Self::Front => (DVec3::X, DVec3::Z),
            Self::Top => (DVec3::X, DVec3::Y),
            Self::Back => (DVec3::X, DVec3::NEG_Z),
            Self::Bottom => (DVec3::X, DVec3::NEG_Y),
            Self::Left => (DVec3::NEG_Y, DVec3::Z),
            Self::Right => (DVec3::Y, DVec3::Z),
        };
        Viewer::new(right, up)
    }
}

/// A place in the picture that gets a dimension.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Mark {
    pub(crate) at: DVec2,
    /// Whether the exact place to the right, and up, is known.
    known: (bool, bool),
}

/// Heights within one cut, to be dimensioned beside it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Cross {
    /// The long edge the heights are measured from.
    pub(crate) reference: f64,
    /// Where the heights can be shown: at the first or at the last hole of a row.
    pub(crate) choices: Vec<Heights>,
    pub(crate) name: Named,
    /// It stands for several cuts or holes.
    pub(crate) is_row: bool,
    pub(crate) names: Names,
}

/// Places above each other whose heights count, from the reference on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Heights {
    /// The extent of the cut to the right.
    pub(crate) from: f64,
    pub(crate) to: f64,
    pub(crate) places: Vec<DVec2>,
}

/// A short text that belongs to a place.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Note {
    /// The first and the last of the equal places it can stand at.
    pub(crate) at: [DVec2; 2],
    /// Half the size of what the text belongs to.
    pub(crate) half: DVec2,
    pub(crate) text: String,
    /// What it says if there is no room for the whole.
    pub(crate) brief: Option<String>,
    /// It belongs to something that goes through and is on the opposite side as well.
    through: bool,
    pub(crate) kind: ThingKind,
    pub(crate) name: Named,
    /// It stands for several cuts or holes.
    pub(crate) is_row: bool,
}

/// The angle between the trace of an end cut and the length.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Angle {
    pub(crate) at: DVec2,
    /// Along the edge and along the cut, both into the wood.
    pub(crate) edge: DVec2,
    pub(crate) cut: DVec2,
    pub(crate) degrees: f64,
    pub(crate) name: Named,
}

#[derive(Debug)]
pub(crate) struct View {
    pub(crate) side: Side,
    pub(crate) low: DVec2,
    pub(crate) high: DVec2,
    /// Heights count from here: the edge at the underside or at the front of the part.
    pub(crate) reference: f64,
    pub(crate) strokes: Vec<Stroke>,
    pub(crate) centres: Vec<Vec<DVec2>>,
    pub(crate) marks: Vec<Mark>,
    pub(crate) crosses: Vec<Cross>,
    pub(crate) notes: Vec<Note>,
    pub(crate) angles: Vec<Angle>,
    /// What the places are called, to the right and up.
    pub(crate) names: [Names; 2],
}

/// What all views of one part share.
pub(crate) struct Scene<'a> {
    pub(crate) row: &'a PartRow,
    pub(crate) body: &'a Body,
    pub(crate) words: &'a Words,
    pub(crate) language: Language,
    /// The corners that the views of the left and of the right end show.
    seen_at_ends: [Vec<DVec3>; 2],
}

impl<'a> Scene<'a> {
    pub(crate) fn new(
        row: &'a PartRow,
        body: &'a Body,
        words: &'a Words,
        language: Language,
        budget: &mut Budget,
    ) -> Result<Self> {
        let mut scene = Self {
            row,
            body,
            words,
            language,
            seen_at_ends: Default::default(),
        };
        let mut seen_at = |side: Side| -> Result<Vec<DVec3>> {
            let mut seen = Vec::new();
            if scene.end_view_needed(side) {
                let surface = Surface::new(&row.mesh, side.viewer());
                for corner in &body.corners {
                    if scene.shown(side, &surface, corner.point, budget)? {
                        seen.push(corner.point);
                    }
                }
            }
            Ok(seen)
        };
        let seen = [seen_at(Side::Left)?, seen_at(Side::Right)?];
        scene.seen_at_ends = seen;
        Ok(scene)
    }

    /// Whether an end needs a view of its own: it is not one flat rectangle square to the length, or
    /// something is drilled into it.
    pub(crate) fn end_view_needed(&self, side: Side) -> bool {
        let at_left = side == Side::Left;
        let end = if at_left {
            self.body.low.x
        } else {
            self.body.high.x
        };
        let drilled = self
            .body
            .bores
            .iter()
            .any(|bore| self.entry_side(bore) == side);
        let slanted = self.body.groups.iter().filter_map(|g| g.end).any(|plane| {
            (plane.normal().x < 0.0) == at_left && plane.normal().x.abs() < 1.0 - 1e-9
        });
        if drilled || slanted {
            return true;
        }
        let here: Vec<&Corner> = self
            .body
            .corners
            .iter()
            .filter(|corner| (corner.point.x - end).abs() < SAME)
            .collect();
        match self.row.blank {
            Blank::Rect { .. } => {
                let (low, high) = (self.body.low, self.body.high);
                let full = [
                    (low.y, low.z),
                    (high.y, low.z),
                    (low.y, high.z),
                    (high.y, high.z),
                ];
                let is_at = |corner: &Corner, (y, z): (f64, f64)| {
                    (corner.point.y - y).abs() < SAME && (corner.point.z - z).abs() < SAME
                };
                !full.iter().all(|at| here.iter().any(|c| is_at(c, *at)))
                    || !here.iter().all(|c| full.iter().any(|at| is_at(c, *at)))
            }
            Blank::Round { .. } => here.iter().any(|corner| !corner.groups.is_empty()),
            Blank::Panel { .. } => false,
        }
    }

    /// The side a hole is drilled from.
    fn entry_side(&self, bore: &Bore) -> Side {
        let into = |side: Side| -bore.direction.dot(side.viewer().toward);
        let sides: &[Side] = match self.row.blank {
            Blank::Panel { .. } => {
                return if into(Side::Bottom) > 0.7 {
                    Side::Bottom
                } else {
                    Side::Top
                };
            }
            _ => &[
                Side::Front,
                Side::Top,
                Side::Back,
                Side::Bottom,
                Side::Left,
                Side::Right,
            ],
        };
        let bounds = self.row.blank.bounds();
        let on_face = |side: &&Side| {
            let toward = side.viewer().toward;
            let face = bounds.min.dot(toward).max(bounds.max.dot(toward));
            (bore.entry.dot(toward) - face).abs() < SAME && into(**side) > 1e-6
        };
        let steepest = || {
            sides.iter().fold(Side::Front, |best, side| {
                if into(*side) > into(best) + 1e-9 {
                    *side
                } else {
                    best
                }
            })
        };
        sides.iter().find(on_face).copied().unwrap_or_else(steepest)
    }

    pub(crate) fn view(&self, side: Side, budget: &mut Budget) -> Result<View> {
        let viewer = side.viewer();
        let (a, b) = (viewer.flat(self.body.low), viewer.flat(self.body.high));
        let (low, high) = (a.min(b), a.max(b));
        let surface = Surface::new(&self.row.mesh, viewer);
        let mut strokes = surface.strokes(&self.row.mesh, budget)?;
        let is_end = matches!(side, Side::Left | Side::Right);
        if is_end {
            strokes.retain(|stroke| !stroke.hidden);
        }
        let mut corners = Vec::new();
        for corner in &self.body.corners {
            if self.shown(side, &surface, corner.point, budget)? {
                corners.push(corner);
            }
        }
        let repeated = if is_end {
            Shown::default()
        } else {
            repeat::thin(&self.body.repeats, &mut corners)
        };
        let mut points = Vec::new();
        for mark in &self.body.marks {
            if self.shown(side, &surface, mark.point, budget)? {
                points.push(mark);
            }
        }
        // A hole that goes through is marked on both sides.
        let bores: Vec<Bore> = self
            .body
            .bores
            .iter()
            .flat_map(|bore| {
                let from_behind = Bore {
                    entry: bore.tip,
                    tip: bore.entry,
                    direction: -bore.direction,
                    ..*bore
                };
                [Some(*bore), bore.depth.is_none().then_some(from_behind)]
            })
            .flatten()
            .filter(|bore| self.entry_side(bore) == side)
            .collect();
        let mut marks: Vec<Mark> = corners
            .iter()
            .map(|corner| Mark {
                at: viewer.flat(corner.point),
                known: (
                    corner.along(viewer.right).is_some(),
                    corner.along(viewer.up).is_some(),
                ),
            })
            .chain(bores.iter().map(|bore| Mark {
                at: viewer.flat(bore.entry),
                known: (true, true),
            }))
            .chain(points.iter().map(|mark| Mark {
                at: viewer.flat(mark.point),
                known: (true, true),
            }))
            .collect();
        marks.sort_by(|a, b| a.at.x.total_cmp(&b.at.x).then(a.at.y.total_cmp(&b.at.y)));
        marks.dedup_by(|a, b| a.at.distance(b.at) < ONE_VALUE);
        let reference = match side {
            Side::Back | Side::Bottom => high.y,
            _ => low.y,
        };
        let (mut crosses, mut notes) =
            self.pockets(side, &corners, &repeated, (low, high), reference);
        if side == Side::Front && matches!(self.row.blank, Blank::Rect { .. }) {
            notes.extend(self.deepest_places());
        }
        let names = self.names(side, &corners, &repeated, &bores, &points, [low, high]);
        let mut rows: Vec<Row> = self.holes(viewer, &bores, low.x, &mut notes);
        let mut centres = self.centre_lines(side);
        for mark in points {
            let at = viewer.flat(mark.point);
            // The arms get their length on the paper.
            centres.push(vec![at - DVec2::X * 1e-3, at + DVec2::X * 1e-3]);
            centres.push(vec![at - DVec2::Y * 1e-3, at + DVec2::Y * 1e-3]);
            let own = Source::point(&mark.label);
            rows.push(Row {
                ends: [at; 2],
                radius: 0.0,
                made_by: vec![own],
            });
            notes.push(Note {
                at: [at; 2],
                half: DVec2::ZERO,
                text: clean(&mark.label),
                brief: None,
                through: false,
                kind: ThingKind::Note,
                name: Named::plain(&format!("note/{}", mark_key(&mark.label))),
                is_row: false,
            });
        }
        if !is_end {
            rows.retain(|row| {
                let y = row.ends[0].y;
                (y - low.y).abs() > ONE_VALUE && (y - high.y).abs() > ONE_VALUE
            });
            crosses.extend(row_heights(&rows, reference, low));
        }
        Ok(View {
            side,
            low,
            high,
            reference,
            strokes,
            centres,
            marks,
            crosses,
            notes,
            angles: if is_end {
                Vec::new()
            } else {
                self.angles(viewer, &corners)
            },
            names,
        })
    }

    /// What the places of a view are called, to the right and up.
    fn names(
        &self,
        side: Side,
        corners: &[&Corner],
        repeated: &Shown,
        bores: &[Bore],
        points: &[&Mark3],
        [low, high]: [DVec2; 2],
    ) -> [Names; 2] {
        let viewer = side.viewer();
        let mut ends = names::ends(side, &self.row.blank).into_iter();
        [
            (viewer.right, low.x, high.x, false),
            (viewer.up, low.y, high.y, true),
        ]
        .map(|(along, low, high, is_up)| {
            let flat = |point: DVec3| {
                let at = viewer.flat(point);
                if is_up { at.y } else { at.x }
            };
            let ends = ends.next().into_iter().flatten().zip([low, high]);
            let mut found: Vec<(f64, Option<Source>)> =
                ends.map(|(own, at)| (at, Some(own))).collect();
            for corner in corners.iter().filter(|own| own.along(along).is_some()) {
                let at = flat(corner.point);
                found.push((at, self.source(corner, along, side, None)));
                // The first one of a row stands for all.
                for first in corner
                    .groups
                    .iter()
                    .filter(|own| repeated.counts.contains_key(own))
                {
                    let others = self.alike(*first).skip(1).take(MOST_ALIKE);
                    let others = others.filter_map(|other| {
                        self.source(corner, along, side, Some([*first, other]))
                    });
                    found.extend(others.map(|own| (at, Some(own))));
                }
            }
            let holes = bores.iter();
            found.extend(holes.map(|own| (flat(own.entry), own.made_by.map(Source::hole))));
            let points = points.iter();
            found.extend(points.map(|own| (flat(own.point), Some(Source::point(&own.label)))));
            Names::new(found, low)
        })
    }

    fn source(
        &self,
        corner: &Corner,
        along: DVec3,
        side: Side,
        alike: Option<[usize; 2]>,
    ) -> Option<Source> {
        names::source(corner, along, side, (self.row, self.body), alike)
    }

    /// The recesses in the row that begins with this one, itself included.
    fn alike(&self, first: usize) -> impl Iterator<Item = usize> + '_ {
        let rows = self.body.repeats.iter();
        let mut own = rows.filter(move |row| row.groups().next() == Some(first));
        own.next().into_iter().flat_map(repeat::Repeat::groups)
    }

    /// What a recess is called, or the row of equal ones that begins with it.
    fn recess_name(&self, group: usize, repeated: &Shown, kind: &str, from_low: f64) -> Named {
        let is_row = repeated.counts.contains_key(&group);
        let others = self.alike(group).skip(1).filter(|_| is_row);
        let keys = std::iter::once(group).chain(others);
        let keys = keys.filter_map(|group| self.cut_key(group));
        several(keys, kind, from_low)
    }

    /// The key of a cut.
    fn cut_key(&self, group: usize) -> Option<String> {
        Some(self.body.groups.get(group)?.made_by?.key())
    }

    /// The key of a face of a cut.
    fn cut_face_key(&self, group: usize, face: usize) -> Option<String> {
        let group = self.body.groups.get(group)?;
        let words = group.called.get(face).map(|(words, _)| words.as_str());
        Some(face_key(group.made_by?, words))
    }

    /// Whether a place is dimensioned on this side: on a long side if it lies on it, everything
    /// else where it is seen.
    fn shown(
        &self,
        side: Side,
        surface: &Surface,
        point: DVec3,
        budget: &mut Budget,
    ) -> Result<bool> {
        if let Blank::Round { diameter, .. } = self.row.blank {
            // The surface bends away at the rim of the view, so the search in the mesh is no help.
            let radius = diameter / 2.0;
            let from_axis = DVec3::new(0.0, point.y - radius, point.z - radius);
            if !matches!(side, Side::Left | Side::Right) && from_axis.length() > radius - SAME {
                return Ok(from_axis.dot(side.viewer().toward) >= -SAME);
            }
        }
        let long = [Side::Front, Side::Top, Side::Back, Side::Bottom];
        if long.contains(&side) && long.iter().any(|long| self.on_face(*long, point)) {
            return Ok(self.on_face(side, point));
        }
        Ok(!surface.hides(point, budget)?)
    }

    fn on_face(&self, side: Side, point: DVec3) -> bool {
        if matches!(self.row.blank, Blank::Round { .. }) {
            return false;
        }
        let toward = side.viewer().toward;
        let bounds = self.row.blank.bounds();
        let face = bounds.min.dot(toward).max(bounds.max.dot(toward));
        (point.dot(toward) - face).abs() < SAME
    }

    /// The heights and depths of notches and mortises that open to this side.
    fn pockets(
        &self,
        side: Side,
        corners: &[&Corner],
        repeated: &Shown,
        (low, high): (DVec2, DVec2),
        reference: f64,
    ) -> (Vec<Cross>, Vec<Note>) {
        let viewer = side.viewer();
        let is_end = matches!(side, Side::Left | Side::Right);
        let mut by_group: BTreeMap<usize, Vec<&Corner>> = BTreeMap::new();
        for corner in corners {
            for group in corner.groups.iter().filter(|g| !repeated.brief.contains(g)) {
                by_group.entry(*group).or_default().push(corner);
            }
        }
        let mut deepest: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
        let bounds = self.row.blank.bounds();
        let face = bounds
            .min
            .dot(viewer.toward)
            .max(bounds.max.dot(viewer.toward));
        for corner in &self.body.corners {
            let depth = face - corner.point.dot(viewer.toward);
            for group in &corner.groups {
                let range = deepest.entry(*group).or_insert((f64::MAX, 0.0));
                if depth > SAME {
                    range.0 = range.0.min(depth);
                }
                range.1 = range.1.max(depth);
            }
        }
        let thickness = (bounds.max - bounds.min).dot(viewer.toward).abs();
        let (mut crosses, mut notes) = (Vec::new(), Vec::new());
        for (group, corners) in by_group {
            if is_end || self.body.groups.get(group).is_some_and(|g| g.end.is_some()) {
                continue;
            }
            let flat: Vec<DVec2> = corners.iter().map(|c| viewer.flat(c.point)).collect();
            let from = flat.iter().fold(DVec2::MAX, |a, b| a.min(*b));
            let to = flat.iter().fold(DVec2::MIN, |a, b| a.max(*b));
            let (touches_low, touches_high) =
                ((from.y - low.y).abs() < SAME, (to.y - high.y).abs() < SAME);
            let reference = match (touches_low, touches_high) {
                (true, false) => low.y,
                (false, true) => high.y,
                _ => reference,
            };
            let mut places: Vec<DVec2> = corners
                .iter()
                .filter(|corner| corner.along(viewer.up).is_some())
                .map(|corner| viewer.flat(corner.point))
                .filter(|p| (p.y - low.y).abs() > ONE_VALUE && (p.y - high.y).abs() > ONE_VALUE)
                .collect();
            places.sort_by(|a, b| {
                (a.y - reference)
                    .abs()
                    .total_cmp(&(b.y - reference).abs())
                    .then(b.x.total_cmp(&a.x))
            });
            places.dedup_by(|a, b| (a.y - b.y).abs() < ONE_VALUE);
            let closed = !touches_low && !touches_high && (to - from).min_element() > SAME;
            // The view of an end shows the heights that can be seen from there.
            let [left, right] = &self.seen_at_ends;
            let told = |x: f64, end: f64, seen: &[DVec3]| {
                let is_seen = |place: &DVec2| {
                    let mut heights = seen.iter().map(|point| viewer.flat(*point).y);
                    heights.any(|height| (height - place.y).abs() < ONE_VALUE)
                };
                (x - end).abs() < SAME && places.iter().all(is_seen)
            };
            let told = told(from.x, low.x, left) || told(to.x, high.x, right);
            // A recess within the side is marked out there: with its depth go its edges.
            if !places.is_empty() && (closed || !told) {
                let names = corners.iter().map(|corner| {
                    let at = viewer.flat(corner.point).y;
                    (at, self.source(corner, viewer.up, side, None))
                });
                let names = Names::new(names.collect(), low.y);
                let name = self.recess_name(group, repeated, "heights", from.x - low.x);
                crosses.push(Cross {
                    name,
                    is_row: true,
                    names,
                    reference,
                    choices: vec![Heights {
                        from: from.x,
                        to: to.x,
                        places,
                    }],
                });
            }
            let (mut texts, mut through) = (Vec::new(), false);
            let mut brief = None;
            if let (true, Some((shallow, deep))) = (closed, deepest.get(&group)) {
                let recess = self.body.groups.get(group);
                let (own, is_known) = recess.map_or((None, true), |recess| {
                    self.own_recess(recess, viewer, face, *deep)
                });
                let (shallow, deep) = own.as_ref().map_or((*shallow, *deep), |own| own.1);
                let own = own.map(|own| own.0);
                let prism = recess.and_then(|recess| recess.shape.as_ref());
                through = deep >= thickness - SAME
                    || prism.is_some_and(|shape| {
                        self.row
                            .blank
                            .prism_runs_through(shape, viewer.toward, thickness)
                    });
                let level = recess
                    .filter(|own| own.shape.is_some())
                    .and_then(|own| Level::of(&own.planes, viewer.toward, face))
                    .filter(|own| (own.depth - deep).abs() < ONE_VALUE);
                let ground = if through || !is_known || level.is_some() {
                    None
                } else {
                    self.slanting_ground(viewer, group, face, own.as_deref())
                };
                texts.push(if through {
                    self.words.through.to_owned()
                } else if !is_known {
                    self.words.depth_unknown.to_owned()
                } else if let Some(level) = level {
                    let depth = number(deep, 1, self.language);
                    brief = Some(format!("{depth} {}", self.words.deep));
                    level.text(self.words, self.language)
                } else if let Some((angles, least)) = ground {
                    let [least, deep] = [least, deep].map(|depth| number(depth, 1, self.language));
                    let both = format!("{least} {} {deep} {}", self.words.up_to, self.words.deep);
                    match angles {
                        Some(angles) => {
                            brief = Some(both);
                            let most = self.words.at_most;
                            format!("{most} {deep} {}, {angles}", self.words.deep)
                        }
                        None => both,
                    }
                } else {
                    let limit = if deep - shallow > ONE_VALUE {
                        format!("{} ", self.words.at_most)
                    } else {
                        String::new()
                    };
                    let depth = number(deep, 1, self.language);
                    format!("{limit}{depth} {}", self.words.deep)
                });
            }
            if let Some((count, step)) = repeated.counts.get(&group) {
                let step = number(*step, 1, self.language);
                let every = format!("{count}× {} {step}", self.words.every);
                brief = brief.map(|brief| format!("{brief}, {every}"));
                texts.push(every);
            }
            if !texts.is_empty() {
                let name = self.recess_name(group, repeated, "note", from.x - low.x);
                notes.push(Note {
                    kind: ThingKind::Note,
                    name,
                    is_row: true,
                    at: [(from + to) / 2.0; 2],
                    half: (to - from) / 2.0,
                    text: texts.join(", "),
                    brief,
                    through,
                });
            }
        }
        (crosses, notes)
    }

    /// Where another recess has taken the ground of this one away, as where two braces meet in a post: the ends of its
    /// own edges in the wood and its least and its greatest depth. `found` is the depth that the corners of the finished
    /// part tell. The second value is false if nothing tells the depth.
    fn own_recess(
        &self,
        group: &Group,
        viewer: Viewer,
        face: f64,
        found: f64,
    ) -> (Option<OwnRecess>, bool) {
        let shape = group.shape.as_ref();
        let is_told = found > ONE_VALUE;
        let Some(mut ends) = shape.and_then(|shape| ends_in(shape, &self.row.blank)) else {
            return (None, is_told);
        };
        let curve = shape.and_then(OnCurve::of);
        if let Some(curve) = &curve {
            ends.retain(|end| !curve.has(*end));
        }
        let depths = ends.iter().map(|end| face - end.dot(viewer.toward));
        let (shallow, deep) = depths
            .filter(|depth| *depth > SAME)
            .fold((f64::MAX, 0.0), |(low, high): (f64, f64), depth| {
                (low.min(depth), high.max(depth))
            });
        if deep <= found + ONE_VALUE {
            return (None, is_told);
        }
        // The strokes of a curve are not where the wood ends.
        if curve.is_some() {
            return (None, false);
        }
        (Some((ends, (shallow, deep))), true)
    }

    /// The ground of a recess that is not level with the side it is cut from: the angle of each of its flat faces to
    /// that side, from the left or from below, and the least depth of the ground. A ground of more than two faces has no
    /// angles, and a curved one is none of these. `ends` are those of its own edges if another recess has taken its
    /// ground away.
    fn slanting_ground(
        &self,
        viewer: Viewer,
        group: usize,
        face: f64,
        ends: Option<&[DVec3]>,
    ) -> Option<(Option<String>, f64)> {
        let own = self.body.groups.get(group)?;
        if own.shape.as_ref().and_then(OnCurve::of).is_some() {
            return None;
        }
        let planes = &own.planes;
        let corners: Vec<DVec3> = ends.map_or_else(
            || {
                let own = self.body.corners.iter();
                let own = own.filter(|corner| corner.groups.contains(&group));
                own.map(|corner| corner.point).collect()
            },
            <[DVec3]>::to_vec,
        );
        // Where the middle of each face is, its angle and its least depth.
        let mut faces: Vec<(DVec2, f64, f64)> = Vec::new();
        for plane in planes {
            // The walls stand square to the side or lean over the ground.
            let angle = (-plane.normal().dot(viewer.toward)).clamp(-1.0, 1.0).acos();
            if angle.to_degrees() > 89.5 || ends.is_none() && !has_face(&self.row.mesh, plane) {
                continue;
            }
            let own = corners
                .iter()
                .filter(|corner| plane.signed_distance(**corner).abs() < SAME);
            let (mut sum, mut count, mut least) = (DVec2::ZERO, 0.0, f64::MAX);
            for corner in own {
                sum += viewer.flat(*corner);
                count += 1.0;
                least = least.min(face - corner.dot(viewer.toward));
            }
            if count > 0.0 {
                faces.push((sum / count, angle.to_degrees(), least.max(0.0)));
            }
        }
        if faces.iter().all(|(_, degrees, _)| *degrees < 0.05) {
            return None;
        }
        let least = faces.iter().fold(f64::MAX, |least, face| least.min(face.2));
        let degrees = |degrees: f64| format!("{}°", number(degrees, 1, self.language));
        let words = self.words;
        let angles = match faces.as_mut_slice() {
            [(_, one, _)] => Some(format!("{} {}", words.ground, degrees(*one))),
            [one, two] => {
                let way = (one.0 - two.0).abs();
                let is_along = way.x >= way.y;
                let turned = if is_along {
                    one.0.x > two.0.x
                } else {
                    one.0.y > two.0.y
                };
                if turned {
                    std::mem::swap(one, two);
                }
                let [first, second] = if is_along {
                    [words.at_left, words.at_right]
                } else {
                    [words.at_foot, words.at_head]
                };
                let (one, two) = (degrees(one.1), degrees(two.1));
                Some(format!("{} {first} {one}, {second} {two}", words.ground))
            }
            _ => None,
        };
        Some((angles, least))
    }

    /// Notches that go deeper inside the wood than at its sides, as those of a hip rafter over the corner of
    /// two plates: the side shows the lesser depth, and the timber breaks where the wood left is least.
    fn deepest_places(&self) -> Vec<Note> {
        let (low, high) = (self.body.low, self.body.high);
        let mut places: Vec<(Vec<usize>, Vec<&Corner>)> = Vec::new();
        for corner in &self.body.corners {
            if corner.touches.is_empty() || corner.along(DVec3::Z).is_none() {
                continue;
            }
            // Bodies that share a corner make one notch.
            let (mut own, mut corners) = (corner.touches.clone(), vec![corner]);
            places.retain_mut(|(groups, others)| {
                let is_apart = !groups.iter().any(|group| own.contains(group));
                if !is_apart {
                    own.append(groups);
                    corners.append(others);
                }
                is_apart
            });
            places.push((own, corners));
        }
        let mut notes = Vec::new();
        for (groups, corners) in places {
            let at = |z: f64| {
                let mut points = corners.iter().map(|corner| corner.point.z);
                points.any(|point| (point - z).abs() < SAME)
            };
            let from_below = at(low.z);
            if from_below == at(high.z) {
                continue;
            }
            let depth = |corner: &Corner| {
                if from_below {
                    corner.point.z - low.z
                } else {
                    high.z - corner.point.z
                }
            };
            let is_side = |corner: &&&Corner| {
                [low.y, high.y]
                    .iter()
                    .any(|y| (corner.point.y - y).abs() < SAME)
            };
            let at_side = corners.iter().filter(is_side).map(|corner| depth(corner));
            let at_side = at_side.fold(0.0, f64::max);
            let deepest = corners.iter().max_by(|a, b| depth(a).total_cmp(&depth(b)));
            let Some(deepest) = deepest.filter(|corner| depth(corner) > at_side + ONE_VALUE) else {
                continue;
            };
            // One that does not open to the sides is a mortise and has its depth on the other views.
            if at_side < ONE_VALUE {
                continue;
            }
            let left = self.wood_beyond(deepest.point, from_below);
            let value = |value: f64| number(value, 1, self.language);
            let keys: BTreeSet<usize> = groups.into_iter().collect();
            let keys = keys.into_iter().filter_map(|group| self.cut_key(group));
            notes.push(Note {
                kind: ThingKind::Note,
                name: several(keys, "note/deepest", deepest.point.x - low.x),
                is_row: true,
                at: [Side::Front.viewer().flat(deepest.point); 2],
                half: DVec2::ZERO,
                text: format!(
                    "{} {}, {} {}",
                    self.words.deepest,
                    value(depth(deepest)),
                    self.words.remains,
                    value(left)
                ),
                brief: None,
                through: false,
            });
        }
        notes
    }

    /// How much wood there is from a place to the opposite long side, or to a bevel along it.
    fn wood_beyond(&self, place: DVec3, upwards: bool) -> f64 {
        let toward = if upwards { DVec3::Z } else { DVec3::NEG_Z };
        let edge = if upwards {
            self.body.high.z
        } else {
            self.body.low.z
        };
        let bevels = self.body.groups.iter();
        let bevels = bevels.filter(|group| group.end.is_none() && group.shape.is_none());
        let bevels = bevels.flat_map(|group| &group.planes);
        let reach = bevels.filter_map(|plane| {
            let slope = plane.normal().dot(toward);
            (slope > 1e-6).then(|| -plane.signed_distance(place) / slope)
        });
        reach.fold((edge - place.z).abs(), f64::min).max(0.0)
    }

    /// The holes drilled from this side as rows of equal ones, and their labels. A label counts the
    /// holes of a row, or all of them if the side has only one kind.
    fn holes(&self, viewer: Viewer, bores: &[Bore], low: f64, notes: &mut Vec<Note>) -> Vec<Row> {
        let mut kinds: BTreeMap<_, BTreeMap<i64, Vec<&Bore>>> = BTreeMap::new();
        for bore in bores {
            let tilt = viewer.see(bore.direction) * 100.0;
            let kind = (
                key(bore.diameter),
                bore.depth.map(key),
                key(tilt.x),
                key(tilt.y),
            );
            let height = key(viewer.flat(bore.entry).y);
            let rows = kinds.entry(kind).or_default();
            rows.entry(height).or_default().push(bore);
        }
        let single_kind = kinds.len() == 1;
        let mut found = Vec::new();
        for rows in kinds.into_values() {
            let rows: Vec<Vec<&Bore>> = rows.into_values().collect();
            for row in &rows {
                if let Some((ends, bore)) = first_and_last(viewer, row) {
                    found.push(Row {
                        ends,
                        radius: bore.diameter / 2.0,
                        made_by: sources(row),
                    });
                }
            }
            let labelled = if single_kind {
                vec![rows.concat()]
            } else {
                rows
            };
            for row in labelled {
                if let Some((ends, bore)) = first_and_last(viewer, &row) {
                    let keys = sources(&row).into_iter().map(|own| own.key().to_owned());
                    notes.push(Note {
                        kind: ThingKind::Bore,
                        name: several(keys, "bore", ends[0].x - low),
                        is_row: true,
                        at: ends,
                        half: DVec2::splat(bore.diameter / 2.0),
                        text: self.hole_label(viewer, bore, row.len()),
                        brief: None,
                        through: bore.depth.is_none(),
                    });
                }
            }
        }
        found
    }

    fn hole_label(&self, viewer: Viewer, bore: &Bore, many: usize) -> String {
        let value = |value: f64| number(value, 1, self.language);
        let mut text = if many > 1 {
            format!("{many}× ")
        } else {
            String::new()
        };
        text.push_str(&format!("Ø{}, ", value(bore.diameter)));
        match bore.depth {
            Some(depth) => text.push_str(&format!("{} {}", value(depth), self.words.deep)),
            None => text.push_str(self.words.through),
        }
        let slope = -bore.direction.dot(viewer.toward);
        if slope > 1e-6 && slope < 1.0 - 1e-6 {
            let degrees = value(slope.clamp(-1.0, 1.0).asin().to_degrees());
            text.push_str(&format!(", {degrees}° {}", self.words.to_surface));
        }
        text
    }

    /// The axes of all holes, and of a round beam. A view of an end only shows holes in that end.
    fn centre_lines(&self, side: Side) -> Vec<Vec<DVec2>> {
        let viewer = side.viewer();
        let is_end = matches!(side, Side::Left | Side::Right);
        let mut lines = Vec::new();
        for bore in &self.body.bores {
            let (from, to) = (viewer.flat(bore.entry), viewer.flat(bore.tip));
            let slope = bore.direction.dot(viewer.toward);
            // Far ends of blind holes are not seen and get no cross.
            if slope.abs() > 1.0 - 1e-6 {
                if slope < 0.0 || bore.depth.is_none() {
                    let arm = bore.diameter / 2.0;
                    lines.push(vec![from - DVec2::X * arm, from + DVec2::X * arm]);
                    lines.push(vec![from - DVec2::Y * arm, from + DVec2::Y * arm]);
                }
            } else if !is_end {
                lines.push(vec![from, to]);
            }
        }
        if let Blank::Round { diameter, .. } = self.row.blank {
            let middle = DVec3::new(0.0, diameter / 2.0, diameter / 2.0);
            let axis = viewer.see(DVec3::X);
            let at = |x: f64| viewer.flat(middle.with_x(x));
            if axis.z.abs() < 0.5 {
                lines.push(vec![at(self.body.low.x), at(self.body.high.x)]);
            } else {
                let radius = diameter / 2.0;
                let centre = at(0.0);
                lines.push(vec![centre - DVec2::X * radius, centre + DVec2::X * radius]);
                lines.push(vec![centre - DVec2::Y * radius, centre + DVec2::Y * radius]);
            }
        }
        lines
    }

    fn angles(&self, viewer: Viewer, corners: &[&Corner]) -> Vec<Angle> {
        let mut angles = Vec::new();
        let ends = self.body.groups.iter().enumerate();
        let ends = ends.filter_map(|(index, group)| Some((group.end?, vec![index], None)));
        let shoulders = self.body.shoulders.iter();
        let shoulders = shoulders.map(|own| (own.plane, own.groups.clone(), Some(&own.faces)));
        let (low, high) = (self.body.low, self.body.high);
        let (low, high) = (viewer.flat(low).y, viewer.flat(high).y);
        for (plane, groups, faces) in ends.chain(shoulders) {
            let is_shoulder = faces.is_some();
            let trace = viewer
                .flat(plane.normal().cross(viewer.toward))
                .normalize_or_zero();
            if trace.x.abs() < 1e-4 || trace.y.abs() < 1e-4 {
                continue;
            }
            let upwards = if trace.y > 0.0 { trace } else { -trace };
            let edge = DVec2::new(-plane.normal().x.signum(), 0.0);
            let own = corners
                .iter()
                .filter(|corner| groups.iter().any(|group| corner.groups.contains(group)))
                .filter(|corner| plane.signed_distance(corner.point).abs() < SAME)
                .map(|corner| viewer.flat(corner.point))
                // Beside a tenon the shoulder may begin within the side; its angle belongs to the edge.
                .filter(|at| {
                    !is_shoulder || (at.y - low).abs() < SAME || (at.y - high).abs() < SAME
                });
            // The sharp corner lies at the lower or at the upper edge.
            let (at, cut) = if upwards.dot(edge) > 0.0 {
                (own.min_by(|a, b| a.y.total_cmp(&b.y)), upwards)
            } else {
                (own.max_by(|a, b| a.y.total_cmp(&b.y)), -upwards)
            };
            if let Some(at) = at {
                let faces = faces.map_or(&[][..], Vec::as_slice).iter().copied();
                let own = groups.iter().zip(faces.chain(std::iter::repeat(0)));
                let keys = own.filter_map(|(group, face)| self.cut_face_key(*group, face));
                let from_low = at.x - viewer.flat(self.body.low).x;
                angles.push(Angle {
                    name: several(keys, "slope", from_low),
                    at,
                    edge,
                    cut,
                    degrees: cut.y.abs().atan2(cut.x.abs()).to_degrees(),
                });
            }
        }
        angles
    }
}

/// Equal holes at one height, or a single point.
struct Row {
    /// The first and the last.
    ends: [DVec2; 2],
    radius: f64,
    made_by: Vec<Source>,
}

/// The names of holes in their order.
fn sources(row: &[&Bore]) -> Vec<Source> {
    let mut own: Vec<MadeBy> = row.iter().filter_map(|bore| bore.made_by).collect();
    own.sort_unstable();
    own.into_iter().map(Source::hole).collect()
}

#[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
fn key(value: f64) -> i64 {
    (value / ONE_VALUE).round() as i64
}

fn first_and_last<'a>(viewer: Viewer, row: &[&'a Bore]) -> Option<([DVec2; 2], &'a Bore)> {
    let place = |bore: &&Bore| viewer.flat(bore.entry);
    // Among holes above each other the choice is the same when seen from behind.
    let by_place = |a: &&&Bore, b: &&&Bore| {
        let (a, b) = (place(a), place(b));
        a.x.total_cmp(&b.x).then(a.y.abs().total_cmp(&b.y.abs()))
    };
    let first = row.iter().min_by(by_place)?;
    let last = row.iter().max_by(by_place)?;
    Some(([place(first), place(last)], first))
}

/// The heights of rows. Rows that start and end at the same places share one dimension line.
fn row_heights(rows: &[Row], reference: f64, low: DVec2) -> Vec<Cross> {
    let mut columns: BTreeMap<(i64, i64), Vec<&Row>> = BTreeMap::new();
    for row in rows {
        let [first, last] = row.ends;
        columns
            .entry((key(first.x), key(last.x)))
            .or_default()
            .push(row);
    }
    let heights = |rows: &[&Row], end: fn(&Row) -> DVec2| {
        let mut places: Vec<DVec2> = rows.iter().map(|row| end(row)).collect();
        places.sort_by(|a, b| {
            let away = |p: &DVec2| (p.y - reference).abs();
            away(a).total_cmp(&away(b))
        });
        places.dedup_by(|a, b| (a.y - b.y).abs() < ONE_VALUE);
        let edge = |side: f64| rows.iter().map(move |row| end(row).x + side * row.radius);
        Heights {
            from: edge(-1.0).fold(f64::MAX, f64::min),
            to: edge(1.0).fold(f64::MIN, f64::max),
            places,
        }
    };
    columns
        .into_values()
        .map(|rows| Cross {
            name: {
                let mut keys: Vec<&Source> = rows.iter().flat_map(|row| &row.made_by).collect();
                keys.sort_unstable();
                let from = rows.first().map_or(low.x, |row| row.ends[0].x);
                let keys = keys.into_iter().map(|own| own.key().to_owned());
                several(keys, "heights", from - low.x)
            },
            is_row: true,
            names: {
                let own = rows.iter().flat_map(|row| {
                    let own = row.made_by.iter().cloned().map(Some);
                    let own = own.chain(row.made_by.is_empty().then_some(None));
                    own.map(|own| (row.ends[0].y, own))
                });
                Names::new(own.collect(), low.y)
            },
            reference,
            choices: vec![
                heights(&rows, |row| row.ends[0]),
                heights(&rows, |row| row.ends[1]),
            ],
        })
        .collect()
}

impl View {
    /// The places to the right that get a dimension, once each. Two marks above each other count
    /// once; the one nearer to `towards` is kept.
    pub(crate) fn values_right(&self, towards: f64) -> Vec<DVec2> {
        distinct(
            self.marks.iter().filter(|m| m.known.0).map(|m| m.at),
            |p| p.x,
            |p| (p.y - towards).abs(),
        )
    }

    /// The same for the heights.
    pub(crate) fn values_up(&self, towards: f64) -> Vec<DVec2> {
        distinct(
            self.marks.iter().filter(|m| m.known.1).map(|m| m.at),
            |p| p.y,
            |p| (p.x - towards).abs(),
        )
    }

    /// Whether everything on this side repeats what the opposite side shows, seen through the wood.
    pub(crate) fn repeats(&self, opposite: &Self) -> bool {
        let notes = |view: &Self, turn: f64| {
            let texts = view.notes.iter();
            let mut texts: Vec<_> = texts
                .map(|n| (tenths(n.at[0], turn), n.text.clone()))
                .collect();
            texts.sort_unstable();
            texts
        };
        self.places(-1.0) == opposite.places(1.0) && notes(self, -1.0) == notes(opposite, 1.0)
    }

    /// Whether nothing is to be done from this side that the opposite side does not show.
    pub(crate) fn adds_nothing(&self, opposite: &Self) -> bool {
        let known = opposite.places(1.0);
        let is_known = |place| known.binary_search(place).is_ok();
        self.places(-1.0).iter().all(is_known) && self.notes.iter().all(|note| note.through)
    }

    fn places(&self, turn: f64) -> Vec<(i64, i64)> {
        let mut places: Vec<_> = self.marks.iter().map(|m| tenths(m.at, turn)).collect();
        places.sort_unstable();
        places.dedup();
        places
    }
}

/// A place in tenths of a millimetre, turned over with `turn` = -1.
#[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
fn tenths(at: DVec2, turn: f64) -> (i64, i64) {
    (
        (at.x * 10.0).round() as i64,
        (at.y * turn * 10.0).round() as i64,
    )
}

/// One place for each value, in rising order.
fn distinct(
    places: impl Iterator<Item = DVec2>,
    value: impl Fn(&DVec2) -> f64,
    distance: impl Fn(&DVec2) -> f64,
) -> Vec<DVec2> {
    let mut all: Vec<DVec2> = places.collect();
    all.sort_by(|a, b| value(a).total_cmp(&value(b)));
    let mut kept: Vec<DVec2> = Vec::new();
    for place in all {
        match kept.last_mut() {
            Some(last) if (value(&place) - value(last)).abs() < ONE_VALUE => {
                if distance(&place) < distance(last) {
                    *last = place;
                }
            }
            _ => kept.push(place),
        }
    }
    kept
}
