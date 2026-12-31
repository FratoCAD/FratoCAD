//! Running dimensions: one line from the reference edge, a tick at every place and beside it the
//! distance from the reference. The texts are spread so that they never touch.

use frato_geom::DVec2;

use crate::things::Named;
use crate::words::Faces;

/// Height of the numbers in millimetres of paper.
pub(crate) const FIGURE: f64 = 2.2;
/// From the part to the dimension line, and from there to the first row of texts.
pub(crate) const GAP: f64 = 3.6;
const LEAD: f64 = 1.7;
/// Room between two texts beside each other.
const AIR: f64 = 1.1;
/// What a line needs that passes between two texts.
const PASSING: f64 = 0.9;

/// On which side of a view the dimension line lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    Above,
    Below,
    Left,
    Right,
}

impl Edge {
    fn is_level(self) -> bool {
        matches!(self, Self::Above | Self::Below)
    }

    /// The place at `along` the edge and `out` of the view, for an edge at `base`.
    pub(crate) fn place(self, base: f64, along: f64, out: f64) -> DVec2 {
        match self {
            Self::Above => DVec2::new(along, base + out),
            Self::Below => DVec2::new(along, base - out),
            Self::Left => DVec2::new(base - out, along),
            Self::Right => DVec2::new(base + out, along),
        }
    }
}

/// One value of a chain.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Item {
    /// The place along the dimension line on the paper.
    pub(crate) along: f64,
    /// How far inside the view the extension line starts, on the paper.
    pub(crate) inset: f64,
    pub(crate) text: String,
    /// What of the model lies there. Only plans say it.
    pub(crate) name: Named,
}

/// A text written along the dimension line between two places, such as `8 × 625` for a row of
/// equal distances whose ends carry their running values.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Span {
    pub(crate) from: f64,
    pub(crate) to: f64,
    pub(crate) text: String,
    pub(crate) name: Named,
}

#[derive(Debug, Clone, PartialEq)]
struct Slot {
    item: Item,
    /// The middle of the text along the line, and its row.
    middle: f64,
    row: usize,
    width: f64,
}

/// A chain whose texts have found their places.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Chain {
    edge: Edge,
    slots: Vec<Slot>,
    /// Texts stand square to the dimension line.
    square: bool,
    row_depth: f64,
    /// From the view to beyond the last text.
    pub(crate) depth: f64,
    /// Values that found no room.
    pub(crate) omitted: usize,
    /// These values.
    pub(crate) without_room: Vec<String>,
    /// The place of the reference, if it lies on the line.
    origin: Option<f64>,
    spans: Vec<Span>,
}

/// What the drawing of a chain consists of.
pub(crate) struct Drawn {
    pub(crate) lines: Vec<Vec<DVec2>>,
    /// Values that stand right at their ticks have no line to them. Up to where it goes once somebody moves one.
    pub(crate) feet: Vec<(usize, DVec2)>,
    /// The middle of each tick, and for which value it stands.
    pub(crate) ticks: Vec<(usize, DVec2)>,
    /// The middle of the small circle at the reference.
    pub(crate) origin: Option<DVec2>,
    /// Middle, upright, content.
    pub(crate) texts: Vec<(DVec2, bool, String)>,
}

impl Chain {
    /// Places the texts of `items`, which come in order, between `low` and `high`. `origin` is the
    /// place of the reference, if it lies on the line.
    pub(crate) fn plan(
        edge: Edge,
        items: Vec<Item>,
        origin: Option<f64>,
        limits: (f64, f64),
        faces: &Faces,
    ) -> Option<Self> {
        Self::in_rows(edge, items, origin, limits, 2, faces)
    }

    /// The same with at most so many rows of texts that stand square to the line, which take the most room.
    pub(crate) fn in_rows(
        edge: Edge,
        items: Vec<Item>,
        origin: Option<f64>,
        (low, high): (f64, f64),
        most: usize,
        faces: &Faces,
    ) -> Option<Self> {
        let widths: Vec<f64> = items
            .iter()
            .map(|item| faces.width(&item.text, FIGURE, false))
            .collect();
        // Level texts first; if they stand too close, in two rows, then square to the line. A third
        // row would gain nothing, because its lines pass between the texts of the first two.
        let ways = [
            (false, 1, 2.0),
            (false, 2, 2.5),
            (true, 1, 5.0),
            (true, 2, 12.0),
        ];
        let places: Vec<f64> = items.iter().map(|item| item.along).collect();
        for (square, rows, shift) in ways {
            if !square && !edge.is_level() || square && rows > most {
                continue;
            }
            let needs: Vec<f64> = widths
                .iter()
                .map(|width| if square { FIGURE } else { *width } + AIR)
                .collect();
            let middles = spread(&places, &needs, rows, low, high).filter(|middles| {
                let mut shifts = middles.iter().zip(&places).map(|(a, b)| (a - b).abs());
                shifts.all(|moved| moved <= shift)
            });
            if let Some(middles) = middles {
                return Some(Self::with(
                    edge, items, &middles, &widths, square, rows, origin,
                ));
            }
        }
        // Too many values for two rows: every other one goes, the first and the last stay.
        let count = items.len();
        if count < 3 {
            return None;
        }
        let (kept, left_out): (Vec<_>, Vec<_>) = items
            .into_iter()
            .enumerate()
            .partition(|(index, _)| index % 2 == 0 || index + 1 == count);
        let kept: Vec<Item> = kept.into_iter().map(|(_, item)| item).collect();
        let lost = count - kept.len();
        if lost == 0 {
            return None;
        }
        let mut chain = Self::in_rows(edge, kept, origin, (low, high), most, faces)?;
        chain.omitted += lost;
        let left_out = left_out.into_iter().map(|(_, item)| item.text);
        chain.without_room.extend(left_out);
        Some(chain)
    }

    fn with(
        edge: Edge,
        items: Vec<Item>,
        middles: &[f64],
        widths: &[f64],
        square: bool,
        rows: usize,
        origin: Option<f64>,
    ) -> Self {
        let row_depth = if square {
            widths.iter().copied().fold(0.0, f64::max) + AIR
        } else {
            FIGURE + AIR
        };
        let slots = items
            .into_iter()
            .zip(middles)
            .zip(widths)
            .enumerate()
            .map(|(index, ((item, middle), width))| Slot {
                item,
                middle: *middle,
                row: index % rows,
                width: *width,
            })
            .collect();
        #[expect(clippy::cast_precision_loss, reason = "at most two rows")]
        let depth = GAP + LEAD + row_depth * rows as f64;
        Self {
            edge,
            slots,
            square,
            row_depth,
            depth,
            omitted: 0,
            without_room: Vec::new(),
            origin,
            spans: Vec::new(),
        }
    }

    /// The same chain with texts along its line between places.
    pub(crate) fn with_spans(mut self, spans: Vec<Span>) -> Self {
        self.spans = spans;
        self
    }

    /// The same chain with a name for each value, by its place on the line.
    pub(crate) fn named(mut self, name: impl Fn(f64) -> Named) -> Self {
        for slot in &mut self.slots {
            slot.item.name = name(slot.item.along);
        }
        self
    }

    pub(crate) fn is_left(&self) -> bool {
        self.edge == Edge::Left
    }

    /// Whether the place that its values count from lies on its line.
    pub(crate) fn has_origin(&self) -> bool {
        self.origin.is_some()
    }

    /// What its values stand for and where that is along its line, and then the texts along it.
    pub(crate) fn names(&self) -> impl Iterator<Item = (&Named, f64)> {
        let slots = self.slots.iter();
        slots.map(|slot| (&slot.item.name, slot.item.along))
    }

    pub(crate) fn span_names(&self) -> impl Iterator<Item = (&Named, f64)> {
        let spans = self.spans.iter();
        spans.map(|span| (&span.name, span.from.midpoint(span.to)))
    }

    /// A place that is so far along its line, and across it where the chain is.
    pub(crate) fn along(&self, chain: DVec2, along: f64) -> DVec2 {
        if self.edge.is_level() {
            DVec2::new(along, chain.y)
        } else {
            DVec2::new(chain.x, along)
        }
    }

    /// The middle of the text of a span, which lies on the view's side of the line.
    fn span_middle(&self, span: &Span, base: f64) -> DVec2 {
        self.edge
            .place(base, (span.from + span.to) / 2.0, GAP - 0.4 - FIGURE / 2.0)
    }

    /// The same chain further along.
    pub(crate) fn moved(mut self, by: f64) -> Self {
        self.origin = self.origin.map(|origin| origin + by);
        for slot in &mut self.slots {
            slot.item.along += by;
            slot.middle += by;
        }
        for span in &mut self.spans {
            span.from += by;
            span.to += by;
        }
        self
    }

    /// The boxes of the texts, as middle and half size, for an edge of the view at `base`.
    pub(crate) fn boxes(&self, base: f64) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
        self.slots.iter().map(move |slot| {
            let half = if self.square && self.edge.is_level() {
                DVec2::new(FIGURE, slot.width) / 2.0
            } else {
                DVec2::new(slot.width, FIGURE) / 2.0
            };
            (self.middle(slot, base), half)
        })
    }

    fn row_start(&self, slot: &Slot) -> f64 {
        #[expect(clippy::cast_precision_loss, reason = "at most two rows")]
        let row = slot.row as f64;
        GAP + LEAD + self.row_depth * row
    }

    fn middle(&self, slot: &Slot, base: f64) -> DVec2 {
        let half = if self.square { slot.width } else { FIGURE } / 2.0;
        self.edge
            .place(base, slot.middle, self.row_start(slot) + half)
    }

    pub(crate) fn draw(&self, base: f64) -> Drawn {
        let mut drawn = Drawn {
            lines: Vec::new(),
            feet: Vec::new(),
            ticks: Vec::new(),
            origin: self.origin.map(|at| self.edge.place(base, at, GAP)),
            texts: Vec::new(),
        };
        let mut reach = (f64::MAX, f64::MIN);
        if let Some(origin) = self.origin {
            reach = (origin, origin);
        }
        for (at, slot) in self.slots.iter().enumerate() {
            let along = slot.item.along;
            reach = (reach.0.min(along), reach.1.max(along));
            let on_line = self.edge.place(base, along, GAP);
            // A small gap sets the extension line off from the part.
            let start = self.edge.place(base, along, 0.7 - slot.item.inset);
            let mut line = vec![start, on_line];
            let foot = self.row_start(slot) - 0.5;
            let bend = self.edge.place(base, slot.middle, GAP + LEAD - 0.5);
            // Two plates of 60 at 1:20 push the values apart by exactly this, and rounding must not decide it.
            if slot.row > 0 || (slot.middle - along).abs() > 0.3 - 1e-6 {
                line.push(bend);
            } else {
                drawn.feet.push((at, bend));
            }
            if slot.row > 0 {
                line.push(self.edge.place(base, slot.middle, foot));
            }
            drawn.lines.push(line);
            if self
                .origin
                .is_none_or(|origin| (along - origin).abs() > 0.05)
            {
                drawn.ticks.push((at, on_line));
            }
            drawn.texts.push((
                self.middle(slot, base),
                self.square && self.edge.is_level(),
                slot.item.text.clone(),
            ));
        }
        for span in &self.spans {
            drawn.texts.push((
                self.span_middle(span, base),
                !self.edge.is_level(),
                span.text.clone(),
            ));
        }
        drawn.lines.push(vec![
            self.edge.place(base, reach.0, GAP),
            self.edge.place(base, reach.1, GAP),
        ]);
        drawn
    }
}

/// Moves `places` as little as possible so that every text has the room it needs along the line and
/// all stay between `low` and `high`. In two rows a text has only the line to its neighbour beside
/// it.
fn spread(places: &[f64], needs: &[f64], rows: usize, low: f64, high: f64) -> Option<Vec<f64>> {
    let widest = needs.iter().copied().fold(0.0, f64::max);
    // With the needed distances taken out, the rule is only that values must not fall. The best
    // rising values are the averages of the runs that would fall.
    let mut offsets = Vec::with_capacity(places.len());
    let mut offset = 0.0;
    let mut previous: Option<f64> = None;
    for need in needs {
        if let Some(previous) = previous {
            offset += if rows > 1 {
                (widest + PASSING) / 2.0
            } else {
                (previous + need) / 2.0
            };
        }
        previous = Some(*need);
        offsets.push(offset);
    }
    let mut runs: Vec<(f64, usize)> = Vec::new();
    for (place, offset) in places.iter().zip(&offsets) {
        let mut run = (place - offset, 1);
        while let Some(last) = runs.pop_if(|last| last.0 > run.0) {
            let count = last.1 + run.1;
            #[expect(clippy::cast_precision_loss, reason = "far below 2^52")]
            let average = (last.0 * last.1 as f64 + run.0 * run.1 as f64) / count as f64;
            run = (average, count);
        }
        runs.push(run);
    }
    let first = low + needs.first()? / 2.0;
    let last = high - needs.last()? / 2.0 - offset;
    if last < first {
        return None;
    }
    Some(
        runs.into_iter()
            .flat_map(|(value, count)| std::iter::repeat_n(value.clamp(first, last), count))
            .zip(offsets)
            .map(|(value, offset)| value + offset)
            .collect(),
    )
}
