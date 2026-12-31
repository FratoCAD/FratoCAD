//! Rows that fold: entries with rows of their own below them, such as a plan set with its sheets. Here is only which
//! rows there are, which of them are unfolded, and what is pulled to another place. The rows are drawn by a table, and
//! that draws only what is in sight, so an entry with hundreds of rows costs no more than one with four.

use std::collections::BTreeSet;

use egui::{CursorIcon, Key, Modifiers, Rect, Response, Stroke, Ui};

use crate::theme::Theme;

/// An entry as it stands in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Entry {
    /// One that folds, with what is in it, in its own order.
    Group {
        id: u64,
        items: Vec<u64>,
    },
    Single(u64),
}

/// What one row stands for. No two rows are the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Line {
    Head(u64),
    Item { group: u64, id: u64 },
    Single(u64),
}

/// The new order of what is in a group.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Ordered {
    pub group: u64,
    pub items: Vec<u64>,
}

#[derive(Debug, Default)]
pub(crate) struct Folding {
    unfolded: BTreeSet<u64>,
    /// The group and the item that is pulled.
    pulled: Option<(u64, u64)>,
    /// Where the rows in sight were drawn.
    seen: Vec<(usize, Rect)>,
    /// The frame in which they were drawn last.
    drawn: u64,
}

impl Folding {
    pub fn is_unfolded(&self, group: u64) -> bool {
        self.unfolded.contains(&group)
    }

    /// Unfolds a group, or folds it again.
    pub fn turn(&mut self, group: u64) {
        if !self.unfolded.remove(&group) {
            self.unfolded.insert(group);
        }
    }

    /// The rows in their order.
    pub fn lines(&self, entries: &[Entry]) -> Vec<Line> {
        let mut lines = Vec::new();
        for entry in entries {
            match entry {
                Entry::Single(id) => lines.push(Line::Single(*id)),
                Entry::Group { id: group, items } => {
                    lines.push(Line::Head(*group));
                    let items = items.iter().filter(|_| self.is_unfolded(*group));
                    lines.extend(items.map(|id| Line::Item {
                        group: *group,
                        id: *id,
                    }));
                }
            }
        }
        lines
    }

    /// Whoever does not draw the rows any more has let go of what was pulled in them.
    fn forget_if_away(&mut self, ctx: &egui::Context) {
        if ctx.cumulative_frame_nr() > self.drawn + 1 {
            self.pulled = None;
        }
    }

    /// Esc lets go of what is pulled. Returns whether there was something.
    pub fn let_go(&mut self, ctx: &egui::Context) -> bool {
        self.forget_if_away(ctx);
        let is_over = self.pulled.is_some()
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        if is_over {
            self.pulled = None;
        }
        is_over
    }

    pub fn is_pulled(&self, line: Line) -> bool {
        matches!(line, Line::Item { group, id } if self.pulled == Some((group, id)))
    }

    /// Before the rows are drawn.
    pub fn begin(&mut self, ctx: &egui::Context) {
        self.forget_if_away(ctx);
        self.drawn = ctx.cumulative_frame_nr();
        self.seen.clear();
    }

    /// Notes where a row was drawn, and whether somebody begins to pull it.
    pub fn row(&mut self, at: usize, line: Line, response: &Response) {
        self.seen.push((at, response.rect));
        if let Line::Item { group, id } = line
            && response.drag_started_by(egui::PointerButton::Primary)
        {
            self.pulled = Some((group, id));
        }
    }

    /// Before which of its items a group gets what is let go at this height. On its own row it is the first one, and in the
    /// empty room below the rows it is behind the last one, if nothing else stands there. None anywhere else.
    fn place_for(
        &self,
        height: f32,
        lines: &[Line],
        (group, first, count): (u64, usize, usize),
    ) -> Option<usize> {
        let mut seen = self.seen.iter();
        let here = seen.find(|(_, place)| (place.top()..place.bottom()).contains(&height));
        let Some((row, place)) = here else {
            let (row, place) = self.seen.last()?;
            let is_last = first + count == lines.len() && row + 1 == lines.len();
            return (is_last && height >= place.bottom()).then_some(count);
        };
        match lines.get(*row)? {
            Line::Head(own) if *own == group => Some(0),
            Line::Item { group: own, .. } if *own == group => {
                let is_below = height >= place.center().y;
                Some(row.checked_sub(first)? + usize::from(is_below))
            }
            _ => None,
        }
    }

    /// After the rows are drawn in this area: shows where the pulled row would go, and says the new order once it is let go
    /// there. The second value is a row to bring into sight, because the pointer is beyond the rows.
    pub fn pull(
        &mut self,
        ui: &Ui,
        area: Rect,
        lines: &[Line],
        theme: &Theme,
    ) -> (Option<Ordered>, Option<usize>) {
        let Some((group, pulled)) = self.pulled else {
            return (None, None);
        };
        let is_own = |line: &Line| matches!(line, Line::Item { group: own, .. } if *own == group);
        let items = lines.iter().filter_map(|line| match line {
            Line::Item { group: own, id } if *own == group => Some(*id),
            _ => None,
        });
        let items: Vec<u64> = items.collect();
        let (first, from) = (
            lines.iter().position(is_own),
            items.iter().position(|id| *id == pulled),
        );
        let (Some(first), Some(from)) = (first, from) else {
            // It is gone, or its group was folded.
            self.pulled = None;
            return (None, None);
        };
        let last = first + items.len() - 1;
        let (at, is_down) =
            ui.input(|input| (input.pointer.latest_pos(), input.pointer.primary_down()));
        let own = self.seen.iter();
        let own = own.filter(|(row, _)| (first..=last).contains(row));
        let own: Vec<(usize, Rect)> = own.map(|(row, place)| (row - first, *place)).collect();
        let at = at.filter(|at| area.x_range().contains(at.x));
        let to = at.filter(|at| area.contains(*at));
        let to = to.and_then(|at| self.place_for(at.y, lines, (group, first, items.len())));
        if !is_down {
            self.pulled = None;
            let items = to.and_then(|to| moved(&items, from, to));
            return (items.map(|items| Ordered { group, items }), None);
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if let Some(to) = to {
            let above = own.iter().find(|(row, _)| *row == to);
            let above = above.map(|(_, place)| (place.x_range(), place.top()));
            let below = own
                .last()
                .map(|(_, place)| (place.x_range(), place.bottom()));
            if let Some((across, height)) = above.or(below) {
                let line = Stroke::new(2.0, theme.selection_mark);
                ui.painter().hline(across, height, line);
            }
        }
        let next = at.and_then(|at| {
            let ((top, high), (bottom, low)) = (self.seen.first()?, self.seen.last()?);
            // The row at the edge can be cut, so the one behind it.
            if at.y < high.bottom() && *top >= first {
                top.checked_sub(1)
            } else if at.y > low.top() && *bottom < last {
                Some(bottom + 1)
            } else {
                None
            }
        });
        if next.is_some() {
            ui.ctx().request_repaint();
        }
        (None, next)
    }
}

/// The items with one of them before that of another place. None if this changes nothing.
fn moved(items: &[u64], from: usize, to: usize) -> Option<Vec<u64>> {
    let mut next = items.to_vec();
    let own = (from < next.len()).then(|| next.remove(from))?;
    let to = if to > from { to - 1 } else { to };
    next.insert(to.min(next.len()), own);
    (next != items).then_some(next)
}
