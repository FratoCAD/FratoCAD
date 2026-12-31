//! Part numbering, part lists, list layouts, cutting plans, CSV and xlsx output.
//!
//! The crate takes its own input rows ([`PartInput`]) and knows neither the timber model nor the
//! geometry kernel. Identity of parts is decided from the blank and cuts in the element's local
//! frame ([`identity`]); the net volume only serves as a cross-check.

mod boards;
mod build;
mod csv;
mod cutting;
mod effort;
mod error;
mod formula;
mod identity;
mod layout;
mod list;
mod numbering;
mod oversize;
mod part;
mod sawing;
mod table;
mod xlsx;

pub use boards::{
    Board, BoardGroup, BoardPlan, BoardSize, GroupBoards, MOST_BOARD_SIZES, board_groups,
    board_steps, board_table, board_text, plan_boards,
};
pub use build::{
    BuiltList, ListContext, ListItem, Unweighed, build_list, field_label, natural_cmp, typed_number,
};
pub use csv::{CsvSettings, list_to_csv, to_csv};
pub use cutting::{
    Bar, BarPlan, CutGroup, CutPiece, CuttingPlan, CuttingSettings, GroupPlan, LeftOut,
    PlacedPiece, StockLength, cut_groups, cut_section, cutting_table, plan_bars, plan_cutting,
    plan_sections,
};
pub use error::{ListError, Result};
pub use formula::Formula;
pub use identity::{
    ANGLE_TOLERANCE_DEG, IdentitySettings, LENGTH_TOLERANCE, Twin, identical_groups,
    identical_twins, symmetries,
};
pub use layout::{
    ColumnField, ColumnSpec, FieldKind, Filter, ListLayout, MAX_LAYOUT_TEXT, SectionKind, SortKey,
    Unit, builtin_layouts, column_keys, material_layout, order_layout, production_layout,
    sheet_layout,
};
pub use list::MissingVolume;
pub use numbering::{
    Assignment, Conflict, NumberOrder, Numbering, NumberingSettings, PartClass, Shared, number,
    split_by_hand,
};
pub use oversize::{
    Direction, OrderSize, OversizeRule, OversizeRules, RuleMatch, glob, round_up, written,
};
pub use part::{PartInput, Section, infill_amounts};
pub use table::{Align, ListTable, RowKind, TableColumn, TableRow};
pub use xlsx::{to_xlsx, to_xlsx_book};
