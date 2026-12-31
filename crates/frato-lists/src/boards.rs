//! Whole boards to order: the panels of one material and thickness, divided among boards of the sizes there are. Every
//! cut goes from edge to edge, as a panel saw makes it. The search itself is that of the crate `bin-packing`.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use bin_packing::two_d::{
    RectDemand2D, Sheet2D, TwoDAlgorithm, TwoDOptions, TwoDProblem, solve_2d,
};
use frato_command::{Cell, Language, Message};

use crate::build::ListItem;
use crate::effort::{each, share, spent_on};
use crate::error::{ListError, Result};
use crate::oversize::{OversizeRules, written};
use crate::part::Section;
use crate::table::{Align, ListTable, RowKind, TableColumn, TableRow};

/// The most sizes of boards for one material.
pub const MOST_BOARD_SIZES: usize = 10;
/// The most pieces of one material and thickness.
const MOST_PIECES: usize = 20_000;
/// More pieces than this are planned in lots: the search takes far longer with each piece.
const LOT: usize = 200;
/// The steps for one size and one width of the saw cut, for all materials and thicknesses together. A step is one piece
/// against one other of its lot in one of the [`BEAMS`].
const STEPS: u64 = 400_000;
/// So many unfinished plans are followed side by side. More of them save a board in a hundred and take their time.
const BEAMS: [usize; 4] = [8, 4, 2, 1];
/// The ways to lay the pieces that end in cuts from edge to edge.
const WAYS: [TwoDAlgorithm; 7] = [
    TwoDAlgorithm::GuillotineLongerLeftoverAxis,
    TwoDAlgorithm::GuillotineMaxAreaSplit,
    TwoDAlgorithm::GuillotineMinAreaSplit,
    TwoDAlgorithm::GuillotineShorterLeftoverAxis,
    TwoDAlgorithm::Guillotine,
    TwoDAlgorithm::GuillotineBestShortSideFit,
    TwoDAlgorithm::GuillotineBestLongSideFit,
];
/// The rest of a board is not looked for among more pieces than this.
const MOST_ON_A_BOARD: usize = 300;
/// The plan reckons in tenths of a millimetre, as lists write lengths.
const TENTHS: f64 = 10.0;
/// The longest side of a board or a piece, in millimetres.
const LONGEST: f64 = 100_000.0;

/// Two sides of a rectangle in tenths of a millimetre, the longer one first.
type Sides = [u32; 2];

/// A size of boards, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoardSize {
    pub length: f64,
    pub width: f64,
    /// How many of them there are; `None` for as many as needed.
    pub available: Option<u32>,
}

/// The panels of one material and thickness.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardGroup {
    pub material: String,
    pub thickness: f64,
    /// Both sides of the rectangle around each piece, in millimetres.
    pub pieces: Vec<[f64; 2]>,
}

/// A board and what is sawn from it, all in millimetres with the longer side first.
#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct Board {
    pub size: [f64; 2],
    /// The largest piece first.
    pub pieces: Vec<[f64; 2]>,
    /// The largest rectangle that is left.
    pub rest: Option<[f64; 2]>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoardPlan {
    pub boards: Vec<Board>,
    /// Pieces that are larger than every board, or for which no board was left.
    pub unplaced: Vec<[f64; 2]>,
    /// Whether there were so many pieces that less was tried than for a small list.
    pub is_simple: bool,
}

/// The boards for one material and thickness.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupBoards {
    pub material: String,
    pub thickness: f64,
    pub plan: BoardPlan,
}

fn area(sides: &[f64; 2]) -> f64 {
    let [a, b] = sides;
    a * b
}

/// Boards that do not end up in a piece, in percent of the boards.
fn waste<'a>(boards: impl Iterator<Item = &'a Board>) -> f64 {
    let (mut bought, mut used) = (0.0, 0.0);
    for board in boards {
        bought += area(&board.size);
        used += board.pieces.iter().map(area).sum::<f64>();
    }
    if bought > 0.0 {
        (bought - used) / bought * 100.0
    } else {
        0.0
    }
}

impl BoardPlan {
    pub fn waste_percent(&self) -> f64 {
        waste(self.boards.iter())
    }

    /// The area of all boards in mm2.
    pub fn bought(&self) -> f64 {
        self.boards.iter().map(|board| area(&board.size)).sum()
    }

    /// How many boards of each size, the largest size first.
    pub fn to_order(&self) -> Vec<([f64; 2], usize)> {
        let mut sizes: Vec<([f64; 2], usize)> = Vec::new();
        for board in &self.boards {
            match sizes.iter_mut().find(|(size, _)| *size == board.size) {
                Some((_, count)) => *count += 1,
                None => sizes.push((board.size, 1)),
            }
        }
        sizes.sort_by(|a, b| area(&b.0).total_cmp(&area(&a.0)));
        sizes
    }
}

/// The panels of the list by material and thickness, with the sizes to order, up to the next tenth.
pub fn board_groups(items: &[ListItem], rules: &OversizeRules) -> Result<Vec<BoardGroup>> {
    rules.validate()?;
    let mut groups: BTreeMap<(String, u32), Vec<[f64; 2]>> = BTreeMap::new();
    for item in items {
        if !matches!(item.part.section, Section::Panel { .. }) {
            continue;
        }
        item.part.validate()?;
        let size = rules.order_size(&item.part);
        let (Some(width), Some(thickness)) = (size.width, size.height) else {
            continue;
        };
        let key = (item.part.material.trim().to_owned(), up(thickness)?);
        let one = [size.length, width].map(|side| written(side, 1.0, 1));
        let count = usize::try_from(item.quantity.max(1)).unwrap_or(usize::MAX);
        let pieces = groups.entry(key).or_default();
        if pieces.len().saturating_add(count) > MOST_PIECES {
            return Err(ListError::TooLarge("number of pieces"));
        }
        pieces.extend(std::iter::repeat_n(one, count));
    }
    let groups = groups.into_iter().map(|((material, thickness), pieces)| {
        let thickness = millimetres(thickness);
        BoardGroup {
            material,
            thickness,
            pieces,
        }
    });
    Ok(groups.collect())
}

/// A whole number of tenths of a millimetre.
fn tenths(value: f64) -> Result<u32> {
    if !(value.is_finite() && value > 0.0 && value <= LONGEST * TENTHS + 1.0) {
        return Err(ListError::BadSetting("size of a board"));
    }
    Ok(value as u32)
}

/// Up to the next tenth, but for what arithmetic adds.
fn up(length: f64) -> Result<u32> {
    if !(length.is_finite() && length > 0.0 && length <= LONGEST) {
        return Err(ListError::BadSetting("size of a board"));
    }
    tenths((written(length, 1.0, 1) * TENTHS).round())
}

fn millimetres(tenths: u32) -> f64 {
    f64::from(tenths) / TENTHS
}

fn sorted([a, b]: Sides) -> Sides {
    [a.max(b), a.min(b)]
}

fn largest_first([length, width]: &Sides) -> Reverse<(u64, Sides)> {
    Reverse((u64::from(*length) * u64::from(*width), [*length, *width]))
}

fn fits([length, width]: Sides, [board_length, board_width]: Sides) -> bool {
    length <= board_length && width <= board_width
}

/// So many steps each of these groups gets, by its number of pieces. They do not depend on the sizes of the boards: else a
/// further size would make a plan worse than one size alone.
pub fn board_steps(pieces: &[usize]) -> Vec<u64> {
    let [most, ..] = BEAMS;
    let asked = pieces.iter().map(|count| asked_by(*count, most));
    share(&asked.collect::<Vec<_>>(), STEPS)
}

fn asked_by(pieces: usize, beam: usize) -> u64 {
    let of_lot = pieces.min(LOT) * beam;
    spent_on(pieces as u64, of_lot as u64)
}

/// How many plans can be followed with these steps. None if they are too few for a single one.
fn beam_for(pieces: usize, steps: u64) -> Option<usize> {
    let mut beams = BEAMS.into_iter();
    beams.find(|beam| asked_by(pieces, *beam) <= steps)
}

/// Divides the pieces among boards of these sizes, with this width of the saw cut between two pieces. A piece may lie
/// across the board. Of several sizes the plan with the least area of boards is taken: each size is tried as the first, and
/// what does not fit or finds none left goes to the others, the smallest first. The steps are those of [`board_steps`].
pub fn plan_boards(
    pieces: &[[f64; 2]],
    sizes: &[BoardSize],
    kerf: f64,
    steps: u64,
) -> Result<BoardPlan> {
    if sizes.is_empty() || sizes.len() > MOST_BOARD_SIZES {
        return Err(ListError::BadSetting("sizes of the boards"));
    }
    if pieces.len() > MOST_PIECES {
        return Err(ListError::TooLarge("number of pieces"));
    }
    if !(kerf.is_finite() && (0.0..=LONGEST).contains(&kerf)) {
        return Err(ListError::BadSetting("saw kerf"));
    }
    let kerf = if kerf > 0.0 { up(kerf)? } else { 0 };
    let mut stock = Vec::new();
    for size in sizes {
        // A board is never larger than somebody says.
        let sides = [size.length, size.width].map(|side| tenths((side * TENTHS + 1e-6).floor()));
        let [length, width] = sides;
        let sides = sorted([length?, width?]);
        if u64::from(kerf) * 2 >= u64::from(sides[1]) {
            return Err(ListError::BadSetting("saw kerf"));
        }
        stock.push((sides, size.available));
    }
    let mut wanted = Vec::new();
    for [length, width] in pieces {
        wanted.push(sorted([up(*length)?, up(*width)?]));
    }
    wanted.sort_by_key(largest_first);

    // Each size once before all others, and those from the smallest on.
    stock.sort_by_key(|([length, width], _)| u64::from(*length) * u64::from(*width));
    let orders = (0..stock.len()).map(|first| {
        let mut order = stock.clone();
        if let Some(own) = order.get_mut(..=first) {
            own.rotate_right(1);
        }
        order
    });
    let orders: Vec<_> = orders.collect();
    let plans = each(&orders, &|order| {
        one_after_the_other(&wanted, order, kerf, steps)
    });
    let mut best: Option<(Cost, BoardPlan)> = None;
    for plan in plans {
        let plan = plan?;
        if best.as_ref().is_none_or(|best| plan.0 < best.0) {
            best = Some(plan);
        }
    }
    let Some(mut best) = best else {
        return Err(ListError::BadSetting("sizes of the boards"));
    };
    best.1.is_simple = beam_for(wanted.len(), steps) != BEAMS.first().copied();
    let mut plan = best.1;
    plan.boards.sort_by(|a, b| {
        let by_size = area(&b.size).total_cmp(&area(&a.size));
        by_size.then_with(|| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal))
    });
    Ok(plan)
}

/// Pieces that are left over, the area of the boards, and how many there are.
type Cost = (usize, u64, usize);

/// The plan with every piece on a board of the first of these sizes that holds it and is not used up.
fn one_after_the_other(
    wanted: &[Sides],
    sizes: &[(Sides, Option<u32>)],
    kerf: u32,
    steps: u64,
) -> Result<(Cost, BoardPlan)> {
    let mut left = wanted.to_vec();
    let mut bought = 0;
    let mut boards = Vec::new();
    for (size, available) in sizes {
        let (own, mut larger): (Vec<Sides>, Vec<Sides>) =
            left.iter().partition(|piece| fits(**piece, *size));
        let on_these = on_one_size(&own, *size, *available, kerf, steps)?;
        larger.extend(on_these.1);
        larger.sort_by_key(largest_first);
        left = larger;
        bought += u64::from(size[0]) * u64::from(size[1]) * on_these.0.len() as u64;
        boards.extend(on_these.0);
    }
    let cost = (left.len(), bought, boards.len());
    let unplaced = left.into_iter().map(|sides| sides.map(millimetres));
    let plan = BoardPlan {
        boards,
        unplaced: unplaced.collect(),
        is_simple: false,
    };
    Ok((cost, plan))
}

/// Boards of one size with the pieces on them, and the pieces for which there are not enough. `bin-packing` 0.4 gets one
/// size at a time: its order of the places on boards of several sizes is none, and the sort of the standard library panics.
fn on_one_size(
    wanted: &[Sides],
    [board_length, board_width]: Sides,
    mut available: Option<u32>,
    kerf: u32,
    steps: u64,
) -> Result<(Vec<Board>, Vec<Sides>)> {
    let mut unplaced = Vec::new();
    let mut boards = Vec::new();
    // Every lot has large pieces and small ones, or the small ones would find no room beside the large.
    let lots = wanted.len().div_ceil(LOT);
    let beam = beam_for(wanted.len(), steps);
    // Without steps for more, the way that is best for the first lot is taken for the others: they are much alike.
    let mut way = beam.map(|_| TwoDAlgorithm::Auto);
    for lot in 0..lots {
        let own = wanted.iter().skip(lot).step_by(lots);
        if available == Some(0) {
            unplaced.extend(own);
            continue;
        }
        let mut counts: BTreeMap<Sides, usize> = BTreeMap::new();
        for piece in own {
            *counts.entry(*piece).or_default() += 1;
        }
        let demands = counts
            .into_iter()
            .map(|([length, width], quantity)| RectDemand2D {
                name: String::new(),
                width: length,
                height: width,
                quantity,
                can_rotate: true,
            });
        let problem = TwoDProblem {
            sheets: vec![Sheet2D {
                name: String::new(),
                width: board_length,
                height: board_width,
                cost: 1.0,
                quantity: available.and_then(|left| usize::try_from(left).ok()),
                kerf,
                edge_kerf_relief: false,
            }],
            demands: demands.collect(),
        };
        let solve = |way: &TwoDAlgorithm| {
            let options = TwoDOptions {
                algorithm: *way,
                beam_width: beam.unwrap_or(1),
                guillotine_required: true,
                ..TwoDOptions::default()
            };
            solve_2d(problem.clone(), options).map_err(|_| ListError::BadSetting("size of a board"))
        };
        let found = if let Some(way) = &way {
            solve(way)?
        } else {
            let mut best: Option<((usize, usize), TwoDAlgorithm, _)> = None;
            for (own, found) in WAYS.iter().zip(each(&WAYS, &solve)) {
                let found = found?;
                let left: usize = found.unplaced.iter().map(|piece| piece.quantity).sum();
                let cost = (left, found.layouts.len());
                if best.as_ref().is_none_or(|(least, ..)| cost < *least) {
                    best = Some((cost, *own, found));
                }
            }
            let Some((_, own, found)) = best else {
                continue;
            };
            way = Some(own);
            found
        };
        for piece in found.unplaced {
            let sides = sorted([piece.width, piece.height]);
            unplaced.extend(std::iter::repeat_n(sides, piece.quantity));
        }
        for layout in found.layouts {
            available = available.map(|left| left.saturating_sub(1));
            let placed = layout.placements.iter();
            let placed = placed.map(|own| [own.x, own.y, own.width, own.height]);
            let placed: Vec<[u32; 4]> = placed.collect();
            let rest = largest_rest([board_length, board_width], &placed, kerf);
            let pieces = placed
                .iter()
                .map(|[_, _, length, width]| sorted([*length, *width]));
            let mut pieces: Vec<Sides> = pieces.collect();
            pieces.sort_unstable_by(|a, b| b.cmp(a));
            boards.push(Board {
                size: [board_length, board_width].map(millimetres),
                pieces: (pieces.into_iter())
                    .map(|sides| sides.map(millimetres))
                    .collect(),
                rest: rest.map(|sides| sorted(sides).map(millimetres)),
            });
        }
    }
    Ok((boards, unplaced))
}

/// The largest rectangle of a board that no piece and no saw cut along one takes. Each piece is `[x, y, length, width]`.
fn largest_rest(board: [u32; 2], pieces: &[[u32; 4]], kerf: u32) -> Option<Sides> {
    if pieces.len() > MOST_ON_A_BOARD {
        return None;
    }
    let [length, width] = board;
    let taken: Vec<[u32; 4]> = pieces
        .iter()
        .map(|[x, y, along, across]| {
            let to = |from: &u32, by: &u32| from.saturating_add(*by).saturating_add(kerf);
            let from = |at: &u32| at.saturating_sub(kerf);
            [from(x), to(x, along), from(y), to(y, across)]
        })
        .collect();
    let starts = std::iter::once(0).chain(taken.iter().map(|own| own[1]));
    let mut starts: Vec<u32> = starts.collect();
    let ends = std::iter::once(length).chain(taken.iter().map(|own| own[0]));
    let mut ends: Vec<u32> = ends.collect();
    for places in [&mut starts, &mut ends] {
        places.sort_unstable();
        places.dedup();
    }
    let mut across = taken.clone();
    across.sort_unstable_by_key(|own| own[2]);
    let mut best = (0u64, [0, 0]);
    for from in &starts {
        for to in ends.iter().filter(|to| *to > from) {
            let along = to - from;
            // The widest stretch across the board that none of the pieces between the two reaches into.
            let mut free_from = 0;
            let mut widest = 0;
            let between = across.iter().filter(|own| own[0] < *to && own[1] > *from);
            for own in between {
                widest = widest.max(own[2].saturating_sub(free_from));
                free_from = free_from.max(own[3]);
            }
            widest = widest.max(width.saturating_sub(free_from));
            let size = u64::from(along) * u64::from(widest);
            if size > best.0 {
                best = (size, [along, widest]);
            }
        }
    }
    (best.0 > 0).then_some(best.1)
}

/// A side with the decimal it has, and the decimal sign of the language.
fn side(value: f64, german: bool) -> String {
    let text = format!("{value:.1}");
    let text = text.trim_end_matches(".0");
    if german {
        text.replace('.', ",")
    } else {
        text.to_owned()
    }
}

/// `2500 × 1250`.
pub fn board_text(size: &[f64; 2], language: Language) -> String {
    size.map(|value| side(value, language == Language::German))
        .join(" × ")
}

/// `2 × (1250 × 625); 1 × (800 × 600)`.
fn pieces_text(pieces: &[[f64; 2]], language: Language) -> String {
    let mut kinds: Vec<(&[f64; 2], usize)> = Vec::new();
    for piece in pieces {
        match kinds.last_mut() {
            Some((last, count)) if *last == piece => *count += 1,
            _ => kinds.push((piece, 1)),
        }
    }
    let kinds = kinds.iter();
    let texts = kinds.map(|(piece, count)| format!("{count} × ({})", board_text(piece, language)));
    texts.collect::<Vec<_>>().join("; ")
}

/// The plan as a table: equal boards are one row with their count, and below the rows of one material, thickness and size
/// stands how many of them to order.
pub fn board_table(groups: &[GroupBoards], language: Language) -> ListTable {
    let col = |key: &str, en: &str, de: &str, unit: &str, align: Align| TableColumn {
        key: key.to_owned(),
        label: Message::new(en, de),
        unit: unit.to_owned(),
        align,
        sums: key == "boards",
        width: None,
    };
    let columns = vec![
        col("material", "Material", "Material", "", Align::Left),
        col("thickness", "Thickness", "Dicke", "mm", Align::Right),
        col("boards", "Boards", "Platten", "", Align::Right),
        col("size", "Size", "Format", "mm", Align::Left),
        col("pieces", "Pieces", "Zuschnitte", "mm", Align::Left),
        col(
            "offcut",
            "Largest offcut",
            "Größter Rest",
            "mm",
            Align::Left,
        ),
        col("waste", "Waste", "Verschnitt", "%", Align::Right),
    ];
    let whole = |count: usize| Cell::Integer(i64::try_from(count).unwrap_or(i64::MAX));
    let tenth = |value: f64| Cell::Number { value, decimals: 1 };
    let row = |kind: RowKind, cells: Vec<Cell>| TableRow {
        kind,
        cells,
        elements: Vec::new(),
    };
    let mut rows: Vec<TableRow> = Vec::new();
    for group in groups {
        for (size, count) in group.plan.to_order() {
            let first = rows.len();
            let own = group.plan.boards.iter().filter(|board| board.size == size);
            let own: Vec<&Board> = own.collect();
            let mut kinds: Vec<(&Board, usize)> = Vec::new();
            for board in &own {
                match kinds.iter_mut().find(|(known, _)| known == board) {
                    Some((_, count)) => *count += 1,
                    None => kinds.push((board, 1)),
                }
            }
            for (board, count) in kinds {
                let rest = board.rest.map(|rest| board_text(&rest, language));
                rows.push(row(
                    RowKind::Data,
                    vec![
                        Cell::Text(group.material.clone()),
                        tenth(group.thickness),
                        whole(count),
                        Cell::Text(board_text(&size, language)),
                        Cell::Text(pieces_text(&board.pieces, language)),
                        rest.map_or(Cell::Empty, Cell::Text),
                        tenth(waste(std::iter::once(board))),
                    ],
                ));
            }
            rows.push(row(
                RowKind::Subtotal { first, level: 0 },
                vec![
                    Cell::Text(format!("Σ {}", group.material).trim_end().to_owned()),
                    tenth(group.thickness),
                    whole(count),
                    Cell::Text(board_text(&size, language)),
                    Cell::Empty,
                    Cell::Empty,
                    tenth(waste(own.into_iter())),
                ],
            ));
        }
        if !group.plan.unplaced.is_empty() {
            let none = match language {
                Language::German => "nicht untergebracht",
                Language::English => "not placed",
            };
            rows.push(row(
                RowKind::Data,
                vec![
                    Cell::Text(group.material.clone()),
                    tenth(group.thickness),
                    Cell::Empty,
                    Cell::Text(none.to_owned()),
                    Cell::Text(pieces_text(&group.plan.unplaced, language)),
                    Cell::Empty,
                    Cell::Empty,
                ],
            ));
        }
    }
    let boards = groups.iter().flat_map(|group| &group.plan.boards);
    let totals = vec![
        Cell::Text("Σ".to_owned()),
        Cell::Empty,
        whole(boards.clone().count()),
        Cell::Empty,
        Cell::Empty,
        Cell::Empty,
        tenth(waste(boards)),
    ];
    ListTable {
        title: Message::new("Boards to order", "Plattenzuschnitt"),
        head: Vec::new(),
        columns,
        rows,
        totals,
        notes: Vec::new(),
    }
}
