//! Rows of equal timbers, such as the rafters of a roof: where a stretch leaves a gap that is wider than the
//! others in its row, a note says so and gives the line that fills it.

use frato_command::{Language, Message, plural};
use frato_geom::DVec3;
use frato_timber::{Element, ElementId, Kind, Model, Section};

use crate::braces::mm;

/// Places and gaps that differ by less than this are the same.
const SAME: f64 = 1.0;
/// Fewer timbers are no row with a spacing of its own: three posts stand where they are needed.
const LEAST_MEMBERS: usize = 5;
/// Most rows that are named; whoever stretches a whole house looks at them anyway.
const MOST_NAMED: usize = 3;

struct Row<'a> {
    first: &'a Element,
    /// Where each one was and where it is now, along the way of the stretch.
    members: Vec<(f64, f64, ElementId)>,
}

/// The gap that got wider than all others of its row.
struct Gap {
    /// The timber before the gap and the one behind it.
    between: (ElementId, ElementId),
    now: f64,
    /// The widest of the others.
    usual: f64,
}

fn section(element: &Element) -> Option<Section> {
    match &element.kind {
        Kind::Beam { section, .. } => Some(*section),
        Kind::Panel { .. } | Kind::Body(_) => None,
    }
}

impl Row<'_> {
    /// Whether another timber lies beside those of the row, seen along `way`.
    fn takes(&self, other: &Element, way: DVec3) -> bool {
        let (a, b) = (&self.first.frame, &other.frame);
        let aside = (b.origin() - a.origin()).reject_from_normalized(way);
        a.x().dot(b.x()) > 1.0 - 1e-6
            && a.y().dot(b.y()) > 1.0 - 1e-6
            && section(self.first) == section(other)
            && aside.length() < SAME
    }

    fn widened(&mut self) -> Option<Gap> {
        if self.members.len() < LEAST_MEMBERS {
            return None;
        }
        self.members.sort_by(|a, b| a.1.total_cmp(&b.1));
        let gaps = self.members.iter().zip(self.members.iter().skip(1));
        let gaps: Vec<_> = gaps
            .map(|(a, b)| ((a.2, b.2), (b.0 - a.0).abs(), b.1 - a.1))
            .collect();
        let (at, widest) = gaps
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.2.total_cmp(&b.2))?;
        let others = || gaps.iter().enumerate().filter(|(i, _)| *i != at);
        let was = others().map(|(_, gap)| gap.1).fold(0.0, f64::max);
        let usual = others().map(|(_, gap)| gap.2).fold(0.0, f64::max);
        let (between, before, now) = *widest;
        let is_new = usual > SAME && now > usual + SAME && before <= was + SAME;
        is_new.then_some(Gap {
            between,
            now,
            usual,
        })
    }
}

/// Looks at the rows across the way of a stretch.
pub(crate) fn say_wider_gaps(
    before: &Model,
    after: &Model,
    moved: &[ElementId],
    by: DVec3,
    notes: &mut Vec<Message>,
) {
    let Some(way) = by.try_normalize() else {
        return;
    };
    let mut rows: Vec<Row<'_>> = Vec::new();
    for element in moved.iter().filter_map(|id| after.element(*id)) {
        let is_across = element.frame.x().dot(way).abs() < 0.1;
        if is_across
            && section(element).is_some()
            && !rows.iter().any(|row| row.takes(element, way))
        {
            rows.push(Row {
                first: element,
                members: Vec::new(),
            });
        }
    }
    for (id, element) in after.elements() {
        let Some(old) = before.element(id) else {
            continue;
        };
        if let Some(row) = rows.iter_mut().find(|row| row.takes(element, way)) {
            let along = |element: &Element| element.frame.origin().dot(way);
            row.members.push((along(old), along(element), id));
        }
    }
    let gaps: Vec<Gap> = rows.iter_mut().filter_map(Row::widened).collect();
    for gap in gaps.iter().take(MOST_NAMED) {
        notes.push(say(after, gap, way));
    }
    let more = gaps.len().saturating_sub(MOST_NAMED);
    if more > 0 {
        notes.push(Message::new(
            format!(
                "The same goes for {more} more {}.",
                plural(more, "row", "rows")
            ),
            format!(
                "Dasselbe gilt für {more} weitere {}.",
                plural(more, "Reihe", "Reihen")
            ),
        ));
    }
}

fn say(model: &Model, gap: &Gap, way: DVec3) -> Message {
    // A row of thousands of gaps is no row; the divide command takes no more.
    let parts = (gap.now / gap.usual - 1e-6).ceil().clamp(2.0, 10_000.0);
    let between = parts - 1.0;
    let (first, last) = (model.called(gap.between.0), model.called(gap.between.1));
    let step = way * gap.now;
    let text = |language: Language| {
        let values = step.to_array().map(|value| mm(value + 0.0, language));
        (
            mm(gap.now, language),
            mm(gap.usual, language),
            values.join(";"),
        )
    };
    let ((en, usual_en, to_en), (de, usual_de, to_de)) =
        (text(Language::English), text(Language::German));
    let id = gap.between.0.0;
    let one = parts == 2.0;
    Message::new(
        format!(
            "Between {first} and {last} there are {en} mm now, elsewhere in the row at most {usual_en}. This line sets {between} more in between: divide #{id} 0;0;0 {to_en} {parts}"
        ),
        format!(
            "Zwischen {first} und {last} sind es jetzt {de} mm, sonst in der Reihe höchstens {usual_de}. Diese Zeile setzt {} dazwischen: verteilen #{id} 0;0;0 {to_de} {parts}",
            if one {
                "eines".to_owned()
            } else {
                between.to_string()
            }
        ),
    )
}
