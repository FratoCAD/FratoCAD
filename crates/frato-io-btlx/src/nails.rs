//! Fasteners of sheets: one `NailContour`, `CrampContour` or `ScrewContour` for each row. The schema knows more
//! about some of them only in later versions; what 2.1 has no place for goes into user attributes.

use frato_command::Message;
use frato_geom::{DVec3, Frame};

use crate::left::Left;
use crate::processing::Processing;
use crate::side::Dims;
use crate::xml::{Node, num};

/// What a [`NailRow`] consists of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NailKind {
    /// With the width of its back.
    Staple {
        crown: f64,
    },
    Nail,
    Screw,
}

/// Fasteners in one line on a panel, equally spaced, with one at each end.
#[derive(Debug, Clone, PartialEq)]
pub struct NailRow {
    pub kind: NailKind,
    pub diameter: f64,
    pub length: f64,
    /// In the element's own frame, on the face they are driven in from.
    pub from: DVec3,
    pub to: DVec3,
    pub count: u32,
}

/// Rows of the same sheet in another place are the same: this says how they look in the frame `place`, whatever
/// their order and their direction.
pub(crate) fn key(rows: &[NailRow], place: &Frame) -> String {
    let mut all: Vec<String> = rows
        .iter()
        .map(|row| {
            let at = |point: DVec3| {
                let point = place.point_to_world(point);
                // Off the middle between two steps, where many a measure lies.
                point
                    .to_array()
                    .map(|own| (own * 20.0 + 0.123).round() as i64)
            };
            let (from, to) = (at(row.from), at(row.to));
            let (kind, sizes) = (row.kind, (row.diameter, row.length));
            format!(
                "{:?} {:?} {kind:?} {sizes:?} {}",
                from.min(to),
                from.max(to),
                row.count
            )
        })
        .collect();
    all.sort_unstable();
    all.join(";")
}

pub(crate) fn processings(
    rows: &[NailRow],
    dims: &Dims,
    name: &str,
    left: &mut Left,
) -> Vec<Processing> {
    let mut all = Vec::new();
    for row in rows {
        if row.count < 2 {
            left.add(
                Message::new("Single fastener", "Einzelnes Befestigungsmittel"),
                Message::new(
                    "BTLx has rows only. Set it by hand.",
                    "BTLx kennt nur Reihen. Setze es von Hand.",
                ),
                name,
            );
            continue;
        }
        let own = processing(row, dims).filter(Processing::is_finite);
        match own {
            Some(own) => all.push(own),
            None => left.add(
                Message::new("Row of fasteners", "Reihe von Befestigungsmitteln"),
                Message::new(
                    "It lies on neither face of the sheet.",
                    "Sie liegt auf keiner Seite der Platte.",
                ),
                name,
            ),
        }
    }
    all
}

fn processing(row: &NailRow, dims: &Dims) -> Option<Processing> {
    let local = |point| dims.place.point_to_local(point);
    let on = |id: u8| {
        let side = dims.side(id)?;
        let (from, to) = (side.coords(local(row.from)), side.coords(local(row.to)));
        let is_on = from.z.abs() < 0.01 && to.z.abs() < 0.01;
        is_on.then_some((id, from, to))
    };
    let (side, from, to) = on(3).or_else(|| on(1))?;
    let spacing = from.distance(to) / f64::from(row.count.saturating_sub(1));
    let point = |name, at: DVec3| {
        Node::new(name)
            .attr("X", num(at.x))
            .attr("Y", num(at.y))
            .attr("Z", "0")
    };
    let mut line = Node::new("Line").attr("NailSpacing", num(spacing));
    let mut contour = Node::new("Contour");
    let kind = match row.kind {
        NailKind::Staple { .. } => "CrampContour",
        NailKind::Nail => {
            contour = contour.attr("NailLength", num(row.length));
            "NailContour"
        }
        NailKind::Screw => {
            contour = contour.attr("ScrewLength", num(row.length));
            line = line.attr("ScrewDiameter", num(row.diameter));
            "ScrewContour"
        }
    };
    let contour = contour
        .kid(point("StartPoint", from))
        .kid(line.kid(point("EndPoint", to)));
    let mut own = Processing::new(kind, side).user("FratoCAD.Count", row.count.to_string());
    if row.kind != NailKind::Screw {
        own = own.user("FratoCAD.Diameter", num(row.diameter));
    }
    if let NailKind::Staple { crown } = row.kind {
        own = own
            .user("FratoCAD.Length", num(row.length))
            .user("FratoCAD.Crown", num(crown));
    }
    let numbers = [
        from.x,
        from.y,
        to.x,
        to.y,
        spacing,
        row.length,
        row.diameter,
    ];
    let is_finite = numbers.iter().all(|own| own.is_finite());
    is_finite.then(|| own.element(contour))
}
