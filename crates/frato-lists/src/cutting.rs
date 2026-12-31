//! Cutting plan for bars: pieces of one material and section from stock lengths.

use std::collections::HashMap;

use frato_command::{Cell, Language, Message};
use frato_materials::{Filling, Materials};

use crate::build::ListItem;
use crate::effort::share;
use crate::error::{ListError, Result};
use crate::oversize::{OrderSize, OversizeRules, written};
use crate::part::Section;
use crate::sawing::{self, Kind, Stock};
use crate::table::{Align, ListTable, RowKind, TableColumn, TableRow};

const EPS: f64 = 1e-6;
const MAX_PIECES: usize = 100_000;
/// The longest bar and the widest saw cut, in millimetres.
const LONGEST: f64 = 1e7;
/// The steps for all sections of a plan together: for each stock length alone, and for everything that is tried beyond that.
const ALONE: u64 = 4_000_000;
const BEYOND: u64 = 8_000_000;
/// Every section gets so many for a length alone.
const LEAST: u64 = 20_000;
/// The plan is reckoned in whole millionths of a millimetre.
const UNITS: f64 = 1e6;
/// So many of them are arithmetic and no wood.
const SLACK: u64 = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct CutPiece {
    pub label: String,
    /// Length to cut, in millimetres.
    pub length: f64,
    pub count: u32,
    /// Of a board that is sawn lengthwise: the width that is left of it.
    pub ripped: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StockLength {
    pub length: f64,
    /// How many bars of this length there are; `None` for as many as needed.
    pub available: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CuttingSettings {
    pub stock: Vec<StockLength>,
    /// Width of the saw cut between two pieces.
    pub kerf: f64,
    pub trim_start: f64,
    pub trim_end: f64,
    /// Whether the trims give way for a piece that is as long as a bar or a little shorter, so that they alone would ask
    /// for the next length. It is then the only one of its bar.
    pub yields: bool,
}

impl CuttingSettings {
    fn check(&self) -> Result<()> {
        let fine = |x: f64| x.is_finite() && x >= 0.0;
        if self.stock.is_empty() || self.stock.len() > 100 {
            return Err(ListError::BadSetting("stock lengths"));
        }
        if self
            .stock
            .iter()
            .any(|s| !(s.length > 0.0 && s.length <= LONGEST))
        {
            return Err(ListError::BadSetting("stock length"));
        }
        if !(fine(self.kerf)
            && self.kerf <= LONGEST
            && fine(self.trim_start)
            && fine(self.trim_end))
        {
            return Err(ListError::BadSetting("saw kerf or trim"));
        }
        Ok(())
    }

    fn usable(&self, length: f64) -> f64 {
        length - self.trim_start - self.trim_end
    }

    /// Whether a piece comes from a bar of this length.
    pub fn takes(&self, bar: f64, piece: f64) -> bool {
        let room = if self.yields { bar } else { self.usable(bar) };
        piece <= room + EPS
    }
}

/// Pieces of one material and one section.
#[derive(Debug, Clone, PartialEq)]
pub struct CutGroup {
    pub material: String,
    /// For example `80 x 200`.
    pub section: String,
    pub pieces: Vec<CutPiece>,
    /// Beams of steel are no timber to waste.
    pub is_steel: bool,
    /// Whether the section is that of a board, see [`is_board`].
    pub is_board: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlacedPiece {
    pub label: String,
    pub length: f64,
    /// See [`CutPiece::ripped`].
    pub ripped: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub stock_length: f64,
    pub pieces: Vec<PlacedPiece>,
    /// What is left at the end after the last piece, without the end trim.
    pub offcut: f64,
    /// It is one piece, with less than the trims beside it, see [`CuttingSettings::yields`].
    pub is_tight: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarPlan {
    pub bars: Vec<Bar>,
    /// Pieces that fit no stock length, or for which no bar was left.
    pub unplaced: Vec<PlacedPiece>,
    /// No plan is better: every one was looked at, or this one has the fewest bars possible of the only stock length.
    pub optimal: bool,
    /// Fewest bars possible with the longest stock length.
    pub lower_bound_bars: u32,
}

impl BarPlan {
    pub fn stock_total(&self) -> f64 {
        self.bars.iter().map(|b| b.stock_length).sum()
    }

    pub fn pieces_total(&self) -> f64 {
        self.bars
            .iter()
            .flat_map(|b| b.pieces.iter())
            .map(|p| p.length)
            .sum()
    }

    /// Stock that does not end up in a piece (kerf, trims, offcuts), in percent of the stock.
    pub fn waste_percent(&self) -> f64 {
        waste(self.stock_total(), self.pieces_total())
    }
}

fn waste(stock: f64, pieces: f64) -> f64 {
    if stock > 0.0 {
        (stock - pieces) / stock * 100.0
    } else {
        0.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupPlan {
    pub material: String,
    pub section: String,
    pub plan: BarPlan,
    pub is_steel: bool,
}

/// A part that is not sawn, because nobody knows what it is.
#[derive(Debug, Clone, PartialEq)]
pub struct LeftOut {
    pub label: String,
    pub material: String,
    pub section: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CuttingPlan {
    pub groups: Vec<GroupPlan>,
    /// The parts of which there is no solid. The table names them, no bar is reckoned for them.
    pub without_solid: Vec<LeftOut>,
}

impl CuttingPlan {
    pub fn stock_total(&self) -> f64 {
        self.groups.iter().map(|g| g.plan.stock_total()).sum()
    }

    /// Of the timber; that of the steel if there is nothing else.
    pub fn waste_percent(&self) -> f64 {
        let of_timber = self.bars_and_waste(false);
        let own = of_timber.or_else(|| self.bars_and_waste(true));
        own.map_or(0.0, |(_, waste)| waste)
    }

    /// The bars and the waste of the steel, if the plan has timber as well.
    pub fn steel_apart(&self) -> Option<(usize, f64)> {
        self.bars_and_waste(false)?;
        self.bars_and_waste(true)
    }

    fn bars_and_waste(&self, is_steel: bool) -> Option<(usize, f64)> {
        let groups = || self.groups.iter().filter(|own| own.is_steel == is_steel);
        groups().next()?;
        let bars = groups().map(|own| own.plan.bars.len()).sum();
        let stock: f64 = groups().map(|own| own.plan.stock_total()).sum();
        let pieces = groups().map(|own| own.plan.pieces_total()).sum();
        Some((bars, waste(stock, pieces)))
    }
}

/// Plans all groups with the same settings.
pub fn plan_cutting(groups: &[CutGroup], settings: &CuttingSettings) -> Result<CuttingPlan> {
    settings.check()?;
    let all: Vec<_> = groups.iter().map(|own| (own, settings.clone())).collect();
    Ok(CuttingPlan {
        groups: plan_sections(&all)?,
        without_solid: Vec::new(),
    })
}

/// Plans each group with settings of its own. How much is tried is limited for all of them together.
pub fn plan_sections(groups: &[(&CutGroup, CuttingSettings)]) -> Result<Vec<GroupPlan>> {
    let mut asked = Vec::new();
    for (group, _) in groups {
        asked.push(asked_by(&group.pieces)?);
    }
    let alone = share(&asked, ALONE);
    // The small ones first, for they leave the most to the others.
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by_key(|at| asked.get(*at));
    let mut open = BEYOND;
    let mut plans = Vec::new();
    for (done, at) in order.into_iter().enumerate() {
        let (Some((group, settings)), Some(alone)) = (groups.get(at), alone.get(at)) else {
            continue;
        };
        let own = open / (groups.len() - done) as u64;
        let mut left = own;
        let plan = plan_section(&group.pieces, settings, (*alone).max(LEAST), &mut left)?;
        open -= own - left;
        let plan = GroupPlan {
            material: group.material.clone(),
            section: group.section.clone(),
            plan,
            is_steel: group.is_steel,
        };
        plans.push((at, plan));
    }
    plans.sort_by_key(|(at, _)| *at);
    Ok(plans.into_iter().map(|(_, plan)| plan).collect())
}

/// The steps that the best plan of these pieces takes with any one stock length.
fn asked_by(pieces: &[CutPiece]) -> Result<u64> {
    let total: u64 = pieces.iter().map(|p| u64::from(p.count)).sum();
    if total > MAX_PIECES as u64 {
        return Err(ListError::TooLarge("number of pieces"));
    }
    let mut counts: HashMap<u64, u32> = HashMap::new();
    for piece in pieces {
        *counts.entry(units(piece.length)).or_default() += piece.count;
    }
    let kinds = counts.into_iter().map(|(need, count)| Kind { need, count });
    let once = sawing::asked(&kinds.collect::<Vec<_>>());
    Ok(once.saturating_mul(total + 1))
}

/// The bar pieces of the list: panels are not bars, but for boards by the metre, which are bars as wide as the board
/// they are sawn from; parts of one material and order section form
/// a group; the order length (with oversize and rounding) is what is cut, up to the next tenth.
/// Steel is what has a profile or a material of metal.
pub fn cut_groups(
    items: &[ListItem],
    rules: &OversizeRules,
    materials: &Materials,
) -> Result<Vec<CutGroup>> {
    rules.validate()?;
    // The steel comes behind the timber.
    let mut order: Vec<(bool, String, String)> = Vec::new();
    let mut map: HashMap<(bool, String, String), (bool, Vec<CutPiece>)> = HashMap::new();
    for item in items {
        if !item.is_bar() {
            continue;
        }
        item.part.validate()?;
        let (size, ripped) = bought(item, rules);
        let section = section_of(&size);
        // What is written on the plan is what it reckons with.
        let length = written(size.length, 1.0, 1);
        let is_steel = !item.part.profile.is_empty()
            || materials.look(&item.part.material).filling == Filling::Metal;
        let key = (is_steel, item.part.stuff().trim().to_owned(), section);
        let is_board = !is_steel && is_board(&size);
        let (_, pieces) = map.entry(key.clone()).or_insert_with(|| {
            order.push(key.clone());
            (is_board, Vec::new())
        });
        match pieces.iter_mut().find(|p| {
            p.label == item.part.name && (p.length - length).abs() < EPS && p.ripped == ripped
        }) {
            Some(p) => p.count = p.count.saturating_add(item.quantity.max(1)),
            None => pieces.push(CutPiece {
                label: item.part.name.clone(),
                length,
                count: item.quantity.max(1),
                ripped,
            }),
        }
    }
    order.sort();
    Ok(order
        .into_iter()
        .filter_map(|key| {
            let (is_board, pieces) = map.remove(&key)?;
            Some(CutGroup {
                material: key.1,
                section: key.2,
                pieces,
                is_steel: key.0,
                is_board,
            })
        })
        .collect())
}

/// Whether a timber of this section is sold as a board: at most 40 thick and at least 80 wide, as DIN 4074-1 has it.
fn is_board(size: &OrderSize) -> bool {
    match (size.width, size.height) {
        (Some(a), Some(b)) => a.min(b) <= 40.0 + EPS && a.max(b) >= 80.0 - EPS,
        _ => false,
    }
}

/// The section of a part as the plan names it.
pub fn cut_section(item: &ListItem, rules: &OversizeRules) -> String {
    section_of(&bought(item, rules).0)
}

/// The size to buy, and the width that a board is sawn to lengthwise, if it is.
fn bought(item: &ListItem, rules: &OversizeRules) -> (OrderSize, Option<f64>) {
    let section = item.bought_section();
    let size = rules.order_size_from(&item.part, section);
    let Section::Panel { .. } = section else {
        return (size.on_its_side(section), None);
    };
    // The oversize goes to the side that it is meant for, only then the smaller side stands first.
    let width = |size: &OrderSize| size.width.map(|width| written(width, 1.0, 1));
    let ripped = width(&rules.order_size(&item.part))
        .filter(|own| width(&size).is_some_and(|whole| *own < whole - EPS));
    let (a, b) = (size.width, size.height);
    let size = OrderSize {
        width: a.zip(b).map(|(a, b)| a.min(b)),
        height: a.zip(b).map(|(a, b)| a.max(b)),
        ..size
    };
    (size, ripped)
}

fn section_of(size: &OrderSize) -> String {
    match (size.width, size.height) {
        (Some(w), Some(h)) => format!("{} x {}", plain(w), plain(h)),
        (Some(d), None) => format!("Ø {}", plain(d)),
        _ => String::new(),
    }
}

/// A side as the order list has it: one decimal, never less than the timber.
fn plain(x: f64) -> String {
    let text = format!("{:.1}", written(x, 1.0, 1));
    text.trim_end_matches(".0").to_owned()
}

/// A length with one decimal, as in the other lists.
fn length_in(x: f64, german: bool) -> String {
    let text = format!("{x:.1}");
    if german { text.replace('.', ",") } else { text }
}

/// A section as [`plain`] writes its sides, with the decimal sign of the language.
fn section_in(section: &str, german: bool) -> String {
    if german {
        section.replace('.', ",")
    } else {
        section.to_owned()
    }
}

/// Equal bars, which are one row.
struct Pattern {
    lengths: Vec<f64>,
    stock: f64,
    offcut: f64,
    bars: i64,
    /// They are filled by one piece, with less than the trims beside it.
    is_tight: bool,
    /// The boards sawn lengthwise in all of them: length and width.
    ripped: Vec<(f64, f64)>,
}

impl Pattern {
    fn is_like(&self, bar: &Bar, lengths: &[f64]) -> bool {
        let mut pairs = self.lengths.iter().zip(lengths);
        (self.stock - bar.stock_length).abs() < EPS
            && self.is_tight == bar.is_tight
            && self.lengths.len() == lengths.len()
            && pairs.all(|(a, b)| look_alike(*a, *b))
    }
}

/// ` (4 ripped to 106.2)`: the boards in so many equal bars that are sawn lengthwise, the widest first.
fn ripped_in(mut widths: Vec<f64>, bars: i64, german: bool) -> String {
    widths.sort_by(|a, b| b.total_cmp(a));
    let mut kinds: Vec<(f64, usize)> = Vec::new();
    for width in widths {
        match kinds.last_mut() {
            Some(last) if look_alike(last.0, width) => last.1 += 1,
            _ => kinds.push((width, 1)),
        }
    }
    if kinds.is_empty() {
        return String::new();
    }
    let kinds = kinds.iter().map(|(width, count)| {
        let width = section_in(&plain(*width), german);
        if german {
            format!("{count} auf {width} breit gesägt")
        } else {
            format!("{count} ripped to {width}")
        }
    });
    let all = match (bars > 1, german) {
        (false, _) => "",
        (true, true) => "zusammen ",
        (true, false) => "in all ",
    };
    format!(" ({all}{})", kinds.collect::<Vec<_>>().join(", "))
}

/// Whether two lengths are the same as [`length_in`] shows them.
fn look_alike(a: f64, b: f64) -> bool {
    (a * 10.0).round() == (b * 10.0).round()
}

/// Whole millionths of a millimetre. What comes here is at most a few times [`LONGEST`].
fn units(length: f64) -> u64 {
    (length * UNITS).round() as u64
}

/// The stock lengths that a piece fits on, each once. The same length given twice is one with both numbers.
fn merged(settings: &CuttingSettings) -> Vec<(f64, Stock)> {
    let mut stock: Vec<(f64, Stock)> = Vec::new();
    for own in &settings.stock {
        let usable = settings.usable(own.length);
        if usable <= 0.0 {
            continue;
        }
        let new = Stock {
            length: units(own.length),
            room: units(usable + settings.kerf) + SLACK,
            available: own.available,
        };
        match stock.iter_mut().find(|(_, own)| own.length == new.length) {
            Some((_, own)) => {
                let both = own.available.zip(new.available);
                own.available = both.map(|(a, b)| a.saturating_add(b));
            }
            None => stock.push((own.length, new)),
        }
    }
    stock
}

/// Plans one group of bars: as few pieces left over as can be, then the least length of bars, then the fewest bars, then the
/// fewest different ones. With too many different pieces for that, a plan with fewer bars may be longer by half a percent;
/// but for that it is never longer than the plan with one of the stock lengths alone.
pub fn plan_bars(pieces: &[CutPiece], settings: &CuttingSettings) -> Result<BarPlan> {
    asked_by(pieces)?;
    plan_section(pieces, settings, ALONE, &mut { BEYOND })
}

fn plan_section(
    pieces: &[CutPiece],
    settings: &CuttingSettings,
    alone: u64,
    open: &mut u64,
) -> Result<BarPlan> {
    let trimmed = plan_trimmed(pieces, settings, alone, open)?;
    if !settings.yields {
        return Ok(trimmed);
    }
    let mut settings = settings.clone();
    settings.stock.sort_by(|a, b| a.length.total_cmp(&b.length));
    let mut bars = Vec::new();
    let mut others = Vec::new();
    for piece in pieces {
        let mut left = piece.count;
        for at in 0..settings.stock.len() {
            let usable = |own: &StockLength| settings.usable(own.length);
            let Some(own) = settings.stock.get(at).copied() else {
                continue;
            };
            let is_whole = piece.length <= own.length + EPS && piece.length > usable(&own) + EPS;
            if !is_whole || left == 0 {
                continue;
            }
            let count = own.available.map_or(left, |there| there.min(left));
            let bar = Bar {
                stock_length: own.length,
                offcut: (own.length - piece.length).max(0.0),
                is_tight: true,
                pieces: vec![PlacedPiece {
                    label: piece.label.clone(),
                    length: piece.length,
                    ripped: piece.ripped,
                }],
            };
            bars.extend(std::iter::repeat_n(bar, count as usize));
            left -= count;
            if let Some(there) = settings.stock.get_mut(at) {
                there.available = there.available.map(|there| there - count);
            }
        }
        if left > 0 {
            others.push(CutPiece {
                count: left,
                ..piece.clone()
            });
        }
    }
    if bars.is_empty() {
        return Ok(trimmed);
    }
    let rest = plan_trimmed(&others, &settings, alone, open)?;
    // Nothing is left over from a bar that is one piece. With others beside it, not every mixture was looked at.
    let is_best = others.is_empty() && bars.iter().all(|bar| bar.offcut < EPS);
    bars.extend(rest.bars);
    in_order(&mut bars);
    let whole = BarPlan {
        bars,
        unplaced: rest.unplaced,
        optimal: is_best,
        lower_bound_bars: trimmed.lower_bound_bars,
    };
    let cost = |plan: &BarPlan| {
        let length = units(plan.stock_total());
        (plan.unplaced.len(), length, plan.bars.len())
    };
    Ok(if cost(&whole) <= cost(&trimmed) {
        whole
    } else {
        BarPlan {
            optimal: false,
            ..trimmed
        }
    })
}

/// The longest bars first, of equal ones that with the least left.
fn in_order(bars: &mut [Bar]) {
    bars.sort_by(|a, b| {
        let by_length = b.stock_length.total_cmp(&a.stock_length);
        by_length.then_with(|| a.offcut.total_cmp(&b.offcut))
    });
}

fn plan_trimmed(
    pieces: &[CutPiece],
    settings: &CuttingSettings,
    alone: u64,
    open: &mut u64,
) -> Result<BarPlan> {
    settings.check()?;
    let mut all: Vec<PlacedPiece> = Vec::new();
    for piece in pieces {
        if !(piece.length.is_finite() && piece.length > 0.0) {
            return Err(ListError::BadSetting("piece length"));
        }
        let one = PlacedPiece {
            label: piece.label.clone(),
            length: piece.length,
            ripped: piece.ripped,
        };
        all.extend(std::iter::repeat_n(one, piece.count as usize));
    }
    all.sort_by(|a, b| b.length.total_cmp(&a.length));
    let stock = merged(settings);
    let longest = stock.iter().map(|(length, _)| settings.usable(*length));
    let longest = longest.fold(0.0, f64::max);
    let too_long = all.partition_point(|piece| piece.length > longest + EPS);
    let fitting = all.split_off(too_long);
    let mut unplaced = all;

    let need: f64 = fitting.iter().map(|p| p.length + settings.kerf).sum();
    let lower_bound_bars = if need > 0.0 {
        ((need - EPS) / (longest + settings.kerf)).ceil().max(1.0) as u32
    } else {
        0
    };
    let mut kinds: Vec<Kind> = Vec::new();
    // The pieces of each kind, the last one is taken first.
    let mut waiting: Vec<Vec<PlacedPiece>> = Vec::new();
    for piece in fitting {
        let need = units(piece.length + settings.kerf);
        match (kinds.last_mut(), waiting.last_mut()) {
            (Some(kind), Some(own)) if kind.need == need => {
                kind.count += 1;
                own.push(piece);
            }
            _ => {
                kinds.push(Kind { need, count: 1 });
                waiting.push(vec![piece]);
            }
        }
    }
    waiting.iter_mut().for_each(|own| own.reverse());
    let only: Vec<Stock> = stock.iter().map(|(_, own)| *own).collect();
    let plan = sawing::plan(&kinds, &only, alone, open);

    let mut bars = Vec::new();
    for sawn in &plan.bars {
        let stock_length = stock.get(sawn.stock).map_or(0.0, |(length, _)| *length);
        let mut pieces = Vec::new();
        for (kind, count) in &sawn.pieces {
            if let Some(own) = waiting.get_mut(*kind) {
                pieces.extend((0..*count).filter_map(|_| own.pop()));
            }
        }
        let used: f64 = pieces.iter().map(|p| p.length + settings.kerf).sum();
        bars.push(Bar {
            stock_length,
            offcut: (settings.usable(stock_length) + settings.kerf - used).max(0.0),
            is_tight: false,
            pieces,
        });
    }
    unplaced.extend(waiting.into_iter().flat_map(|own| own.into_iter().rev()));
    in_order(&mut bars);
    let has_fewest = stock.len() == 1 && bars.len() as u32 == lower_bound_bars;
    Ok(BarPlan {
        bars,
        unplaced,
        optimal: plan.is_best || has_fewest,
        lower_bound_bars,
    })
}

/// The plan as a table for output: equal bars are one row with their count.
pub fn cutting_table(plan: &CuttingPlan, language: Language) -> ListTable {
    let de = language == Language::German;
    let col = |key: &str, en: &str, de_: &str, unit: &str, align: Align, sums: bool| TableColumn {
        key: key.to_owned(),
        label: Message::new(en, de_),
        unit: unit.to_owned(),
        align,
        sums,
        width: None,
    };
    let columns = vec![
        col("material", "Material", "Material", "", Align::Left, false),
        col(
            "section",
            "Section",
            "Querschnitt",
            "mm",
            Align::Left,
            false,
        ),
        col("bars", "Bars", "Stangen", "", Align::Right, true),
        col(
            "stock_length",
            "Stock length",
            "Lagerlänge",
            "mm",
            Align::Right,
            false,
        ),
        col("pieces", "Pieces", "Zuschnitte", "mm", Align::Left, false),
        col(
            "offcut",
            "Offcut each",
            "Rest je Stange",
            "mm",
            Align::Right,
            false,
        ),
        col("waste", "Waste", "Verschnitt", "%", Align::Right, false),
    ];
    let mut rows = Vec::new();
    let mut bars_total = 0i64;
    // Timber and steel have sums of their own if the plan has both.
    let sums = plan.steel_apart().zip(plan.bars_and_waste(false));
    let sum = |first: usize, name: [&str; 2], (bars, waste): (usize, f64)| TableRow {
        kind: RowKind::Subtotal { first, level: 0 },
        elements: Vec::new(),
        cells: vec![
            Cell::Text(format!("Σ {}", if de { name[1] } else { name[0] })),
            Cell::Empty,
            Cell::Integer(i64::try_from(bars).unwrap_or(i64::MAX)),
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Number {
                value: waste,
                decimals: 1,
            },
        ],
    };
    let mut of_timber = sums.map(|(_, timber)| timber);
    let mut first_of_steel = 0;
    for group in &plan.groups {
        if group.is_steel
            && let Some(timber) = of_timber.take()
        {
            rows.push(sum(0, ["Timber", "Holz"], timber));
            first_of_steel = rows.len();
        }
        let mut patterns: Vec<Pattern> = Vec::new();
        for bar in &group.plan.bars {
            let ripped = bar.pieces.iter();
            let ripped = ripped.filter_map(|p| Some((p.length, p.ripped?)));
            let lengths: Vec<f64> = bar.pieces.iter().map(|p| p.length).collect();
            match patterns.iter_mut().find(|own| own.is_like(bar, &lengths)) {
                Some(own) => {
                    own.bars += 1;
                    own.ripped.extend(ripped);
                }
                None => patterns.push(Pattern {
                    stock: bar.stock_length,
                    offcut: bar.offcut,
                    bars: 1,
                    is_tight: bar.is_tight,
                    ripped: ripped.collect(),
                    lengths,
                }),
            }
        }
        for pattern in patterns {
            let Pattern {
                lengths,
                stock,
                offcut,
                bars: count,
                is_tight,
                ripped,
            } = pattern;
            bars_total += count;
            let mut parts: Vec<(f64, usize)> = Vec::new();
            for l in &lengths {
                match parts.last_mut() {
                    Some(last) if look_alike(last.0, *l) => last.1 += 1,
                    _ => parts.push((*l, 1)),
                }
            }
            let text = parts
                .iter()
                .map(|(l, n)| {
                    let own = ripped.iter().filter(|(length, _)| look_alike(*length, *l));
                    let widths = own.map(|(_, width)| *width).collect();
                    let ripped = ripped_in(widths, count, de);
                    format!("{n} × {}{ripped}", length_in(*l, de))
                })
                .collect::<Vec<_>>()
                .join("; ");
            let text = match (is_tight, de) {
                (false, _) => text,
                (true, true) => text + " (ohne Besäumen)",
                (true, false) => text + " (no trimming)",
            };
            let used: f64 = lengths.iter().sum();
            rows.push(TableRow {
                kind: RowKind::Data,
                elements: Vec::new(),
                cells: vec![
                    Cell::Text(group.material.clone()),
                    Cell::Text(section_in(&group.section, de)),
                    Cell::Integer(count),
                    Cell::Number {
                        value: stock,
                        decimals: 0,
                    },
                    Cell::Text(text),
                    Cell::Number {
                        value: offcut,
                        decimals: 1,
                    },
                    Cell::Number {
                        value: waste(stock, used),
                        decimals: 1,
                    },
                ],
            });
        }
        let mut unplaced: Vec<(f64, usize, Vec<f64>)> = Vec::new();
        let mut pieces: Vec<&PlacedPiece> = group.plan.unplaced.iter().collect();
        pieces.sort_by(|a, b| b.length.total_cmp(&a.length));
        for piece in pieces {
            match unplaced.last_mut() {
                Some(last) if look_alike(last.0, piece.length) => {
                    last.1 += 1;
                    last.2.extend(piece.ripped);
                }
                _ => unplaced.push((piece.length, 1, piece.ripped.into_iter().collect())),
            }
        }
        for (length, count, ripped) in unplaced {
            rows.push(TableRow {
                kind: RowKind::Data,
                elements: Vec::new(),
                cells: vec![
                    Cell::Text(group.material.clone()),
                    Cell::Text(section_in(&group.section, de)),
                    Cell::Empty,
                    Cell::Text(
                        if de {
                            "nicht untergebracht"
                        } else {
                            "not placed"
                        }
                        .to_owned(),
                    ),
                    Cell::Text(format!(
                        "{count} × {}{}",
                        length_in(length, de),
                        ripped_in(ripped, 1, de)
                    )),
                    Cell::Empty,
                    Cell::Empty,
                ],
            });
        }
    }
    if let Some((steel, _)) = sums {
        rows.push(sum(first_of_steel, ["Steel", "Stahl"], steel));
    }
    for part in &plan.without_solid {
        let why = if de { "kein Körper" } else { "no solid" };
        rows.push(TableRow {
            kind: RowKind::Data,
            elements: Vec::new(),
            cells: vec![
                Cell::Text(part.material.clone()),
                Cell::Text(section_in(&part.section, de)),
                Cell::Empty,
                Cell::Text(if de { "nicht gesägt" } else { "not sawn" }.to_owned()),
                Cell::Text(format!("{why}: {}", part.label)),
                Cell::Empty,
                Cell::Empty,
            ],
        });
    }
    let totals = vec![
        Cell::Text("Σ".to_owned()),
        Cell::Empty,
        Cell::Integer(bars_total),
        Cell::Empty,
        Cell::Empty,
        Cell::Empty,
        match sums {
            None if bars_total > 0 => Cell::Number {
                value: plan.waste_percent(),
                decimals: 1,
            },
            // Without bars there is no waste either.
            _ => Cell::Empty,
        },
    ];
    ListTable {
        title: Message::new("Cutting plan", "Zuschnittplan"),
        head: Vec::new(),
        columns,
        rows,
        totals,
        notes: Vec::new(),
    }
}
