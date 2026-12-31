//! Sheathing rows as seen on the paper. The caller supplies both the places and the words.
use std::collections::BTreeSet;

use frato_geom::{DVec2, DVec3, Plane};

use super::{Direction, PlanView, block::Block, far::Far, fasteners, picture::Picture};
use crate::canvas::Canvas;
use crate::error::{DrawingError, Result};
use crate::fingerprint::Fnv;
use crate::hidden::{Budget, keep_positive, rest};
use crate::row::sane;
use crate::sheet::{LineKind, NoRoom};
use crate::things::{Moves, Named, ThingKind};

/// All the sheets that share a rule and a label.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanFixing {
    pub text: String,
    /// In place of the ordinary text if a site row is visible.
    pub site_text: Option<String>,
    pub rows: Vec<FixingRow>,
}

/// One uninterrupted row on the outer face, in world millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct FixingRow {
    pub key: String,
    pub sheet: u64,
    pub outward: DVec3,
    pub ends: [DVec3; 2],
    pub on_site: bool,
}

pub(super) fn check(all: &[PlanFixing]) -> Result<()> {
    let mut count = 0;
    for group in all {
        count += group.rows.len();
        if count > 100_000
            || group.text.len() > 512
            || group
                .site_text
                .as_ref()
                .is_some_and(|text| text.len() > 512)
        {
            return Err(DrawingError::Limit("sheathing rows"));
        }
        for row in &group.rows {
            if row.key.len() > 128
                || !row.outward.is_normalized()
                || !row.ends.into_iter().all(sane)
            {
                return Err(DrawingError::BadPlan("sheathing row"));
            }
        }
    }
    Ok(())
}

impl PlanFixing {
    pub(super) fn add_to(&self, hash: &mut Fnv) {
        hash.text("sheathing");
        hash.text(&self.text);
        if let Some(text) = &self.site_text {
            hash.text(text);
        }
        for row in &self.rows {
            hash.text(&row.key);
            hash.bytes(&row.sheet.to_le_bytes());
            hash.vector(row.outward);
            for end in row.ends {
                hash.vector(end);
            }
            hash.whole(i64::from(row.on_site));
        }
    }
}

impl FixingRow {
    /// Clip to the view before testing what lies in front. A section never brings rows
    /// on the face that was cut away forward to the cut.
    fn within(&self, view: &PlanView, clip: &[Plane]) -> Option<[DVec3; 2]> {
        let [a, b] = self.ends;
        let mut span = (0.0, 1.0);
        for plane in view.bounds.iter().chain(clip) {
            keep_positive(
                &mut span,
                -plane.signed_distance(a),
                -plane.signed_distance(b),
            )?;
        }
        if let Some(cut) = &view.cut {
            let [from, to] = self.ends.map(|at| cut.plane.signed_distance(at));
            keep_positive(&mut span, -from, -to)?;
            if let Some(depth) = cut.depth {
                keep_positive(&mut span, depth + from, depth + to)?;
            }
        }
        Some([a.lerp(b, span.0), a.lerp(b, span.1)])
    }

    fn visible(
        &self,
        picture: &Picture,
        view: &PlanView,
        clip: &[Plane],
        budget: &mut Budget,
    ) -> Result<Vec<[DVec2; 2]>> {
        let viewer = &picture.viewer;
        if view.without.contains(&self.sheet)
            || viewer.toward.dot(self.outward) < 1_f64.to_radians().cos() - 1e-12
        {
            return Ok(Vec::new());
        }
        let Some([a, b]) = self.within(view, clip) else {
            return Ok(Vec::new());
        };
        let [first, last] = self.ends;
        if first == last {
            return Ok(if picture.surface.hides(a, budget)? {
                Vec::new()
            } else {
                vec![[viewer.flat(a); 2]]
            });
        }
        let [a, b] = [a, b].map(|at| viewer.see(at));
        if a.distance(b) < 1e-6 {
            return Ok(Vec::new());
        }
        let hidden = picture.surface.hidden_spans(a, b, None, budget)?;
        let at = |t| a.lerp(b, t).truncate();
        Ok(rest(&hidden)
            .into_iter()
            .map(|(from, to)| [at(from), at(to)])
            .collect())
    }

    fn stroke(
        &self,
        canvas: &mut Canvas<'_>,
        [a, b]: [DVec2; 2],
        zoom: f64,
        budget: &mut Budget,
    ) -> Result<()> {
        if a == b {
            for axis in [DVec2::X, DVec2::Y] {
                let arm = axis * (0.8 * zoom);
                canvas.line(LineKind::Dimension, vec![a - arm, a + arm]);
            }
        } else if self.on_site {
            // Same dash and dot as a centre line, twice the space on either side of the dot.
            let length = a.distance(b);
            let unit = (b - a) / length;
            let mut start = 0.0;
            while start < length {
                budget.spend(1000)?;
                for (offset, size) in [(0.0, 5.0), (6.8, 0.6)] {
                    let from = start + offset * zoom;
                    if from < length {
                        let to = (from + size * zoom).min(length);
                        canvas.line(LineKind::Dimension, vec![a + unit * from, a + unit * to]);
                    }
                }
                start += 9.2 * zoom;
            }
        } else {
            canvas.line(LineKind::Centre, vec![a, b]);
        }
        Ok(())
    }
}

/// Stretches in view coordinates, still independent of paper, scale and changes by hand.
/// Indices refer to the immutable input of this look.
pub(super) struct Visible {
    group: usize,
    row: usize,
    pieces: Vec<[DVec2; 2]>,
}

pub(super) fn seen(
    groups: &[PlanFixing],
    view: &PlanView,
    picture: &Picture,
    budget: &mut Budget,
) -> Result<Vec<Visible>> {
    let mut visible = Vec::new();
    if groups.is_empty() || view.direction == Direction::Isometric {
        return Ok(visible);
    }
    let clip = view
        .clip
        .map(|clip| clip.planes(&picture.viewer))
        .transpose()?
        .unwrap_or_default();
    for (group, own) in groups.iter().enumerate() {
        for (row, line) in own.rows.iter().enumerate() {
            let pieces = line.visible(picture, view, &clip, budget)?;
            if !pieces.is_empty() {
                visible.push(Visible { group, row, pieces });
            }
        }
    }
    Ok(visible)
}

pub(super) struct Label<'a> {
    text: &'a str,
    sheets: BTreeSet<u64>,
    tips: Vec<DVec2>,
}

/// Draw before any part number looks for a clear place. Keep the leaders for later.
pub(super) fn draw<'a>(
    canvas: &mut Canvas<'_>,
    block: &Block<'a>,
    at: DVec2,
    hidden: &BTreeSet<String>,
    budget: &mut Budget,
) -> Result<Vec<Label<'a>>> {
    let mut labels = Vec::new();
    for rows in block.frame.fixings.chunk_by(|a, b| a.group == b.group) {
        let Some(group) = rows
            .first()
            .and_then(|own| block.frame.input.fixings.get(own.group))
        else {
            continue;
        };
        let mut sheets = BTreeSet::new();
        let mut tips = Vec::new();
        let mut site = Vec::new();
        for visible in rows {
            let Some(row) = group.rows.get(visible.row) else {
                continue;
            };
            let name = Named {
                key: row.key.clone(),
                also: Vec::new(),
                parts: vec![row.sheet],
            };
            canvas.begin(ThingKind::Fixing, Moves::Not, name);
            let shown = !hidden.contains(&row.key);
            for piece in &visible.pieces {
                let ends = piece.map(|p| block.place(at, p));
                row.stroke(canvas, ends, block.frame.zoom, budget)?;
                if !shown {
                    continue;
                }
                sheets.insert(row.sheet);
                let [a, b] = ends;
                let tip = (a + b) * 0.5;
                if row.on_site {
                    site.push(tip);
                } else {
                    tips.push(tip);
                }
            }
        }
        let mut text = group.text.as_str();
        if !site.is_empty() {
            text = group.site_text.as_deref().unwrap_or(text);
            tips = site;
        }
        if !tips.is_empty() {
            labels.push(Label { text, sheets, tips });
        }
    }
    canvas.draw_as(None);
    Ok(labels)
}

pub(super) fn label(canvas: &mut Canvas<'_>, labels: Vec<Label<'_>>, far: &Far<'_>) {
    let mut lost = 0;
    for Label { text, sheets, tips } in labels {
        let mut keys = sheets.iter().map(|id| format!("fixing/e{id}/text"));
        let Some(key) = keys.next() else { continue };
        let name = Named {
            key,
            also: keys.collect(),
            parts: sheets.into_iter().collect(),
        };
        // One candidate near either end and one in the middle suffice even on a large element.
        let tips = if let [first, rest @ .., last] = tips.as_slice()
            && rest.len() > 1
        {
            vec![
                *first,
                rest.get(rest.len() / 2).copied().unwrap_or(*last),
                *last,
            ]
        } else {
            tips
        };
        canvas.begin(ThingKind::Note, Moves::Freely, name);
        if let Some(tip) = tips.first() {
            canvas.belongs_to(*tip);
        }
        if lost >= 20 || !fasteners::point_out(canvas, text, &tips, (32.0, Some(far))) {
            lost += 1;
            canvas.sheet.leave_out(NoRoom::Text(text.to_owned()));
        }
    }
    canvas.draw_as(None);
}
