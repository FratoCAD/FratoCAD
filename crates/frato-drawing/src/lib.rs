//! Drawings on paper as PDF, SVG and DXF. A part sheet shows one part with all its sides, so that it
//! can be cut (`docs/specs/part-sheets.md`); a plan shows a whole truss, wall or floor to scale, so
//! that it can be put together (`docs/specs/plans.md`).
//!
//! Like `frato-lists` and `frato-io-ifc`, the crate takes its own plain rows and knows neither the
//! timber model, the session nor the geometry kernel. [`part_sheet`] turns one [`PartRow`] and
//! [`plan_sheet`] one [`PlanInput`] into a [`Sheet`] of lines and texts in paper millimetres;
//! [`to_pdf`], [`to_svg`] and [`to_dxf`] write it. Nothing here reads the clock or a file, so equal
//! input gives equal bytes.
//!
//! What the session fills in for a plan stands with [`plan_sheet`]'s module, [`plan`].
//!
//! # What the session fills in for `sheet.part`
//!
//! One [`PartRow`] per part number, taken from any of its elements. Everything is in the element's
//! local frame, **moved so that the blank begins at X = 0**. The model lets the wood of a beam begin
//! `Part::extension.0` before the element's origin (a tenon at the start), so with
//! `start = part.extension.0`:
//!
//! - `blank`: [`Blank::Rect`] or [`Blank::Round`] with `Part::gross_length()` as length, or
//!   [`Blank::Panel`] with the element's outline and thickness as they are (`start` is 0 there).
//! - `mesh`: the kernel's mesh of the cut solid with `start` added to the X of all `positions` and
//!   `edges`. Use the display quality: the export quality has no limit on the angle and turns small
//!   holes in long beams into polygons. The mesh only decides what is seen and what is hidden.
//! - `features`: [`Feature::from_cuts`] with the blank, `start` and the part's cuts, all in the
//!   element's frame; plus a [`Feature::Point`] for each place to mark, with `start` added by the
//!   caller. **Every number on the sheet comes from the blank and the features.** A cut that is
//!   missing here is drawn without dimensions.
//! - `made_by`: for each feature the joint that makes it and which of its cuts it is, in the same order. The keys of what stands
//!   on the sheet come from it. Without it the sheet is the same, but a change by hand does not find a place that has moved.
//! - `begins`: the X of the element at which the finished part begins, `-start`.
//! - `net_volume`: the exact volume of the cut solid in mm3, `weight` in kilograms if the density is
//!   known.
//! - `name`, `part_number`, `count`, `material`, `group`, `comment`: as in the part list.
//! - `problems`: what is wrong with the joints of the part, for the title block, each in both languages.
//!
//! [`SheetSettings`] adds paper, language, project, file name and the date as text, and for the title block what is
//! known of the project, the firm with its logo, the index of changes and the [`TitleBlock`] with its fields.
//!
//! A row whose mesh lies outside its blank is refused, which catches a forgotten `start`. The
//! sheet shows what was cut, also where a joint has a problem.
//!
//! # Changes by hand
//!
//! [`SeenPart`] holds what is seen of a part, which is most of the work, and draws its sheet with every view at its place and with
//! what was changed by hand. How the parts of a sheet are called is described in `docs/specs/part-sheets.md`.
//!
//! # Whether a printed sheet is still right
//!
//! The title block carries [`PartRow::fingerprint`], also in [`Sheet::fingerprint`]. Fill the row
//! again and compare: another value means that the part has changed since. No mesh is needed for
//! that. [`Sheet::omitted`] counts dimensions that found no room; the sheet says so as well, and the
//! command should.

mod body;
mod canvas;
mod chain;
mod dxf;
mod error;
mod figures;
mod fingerprint;
mod hidden;
mod layout;
mod length;
mod logo;
mod looks;
mod names;
mod old;
mod part;
mod pdf;
pub mod plan;
mod recess;
mod repeat;
mod row;
mod sheet;
mod strip;
mod svg;
mod table;
mod things;
mod title;
mod title_data;
mod title_picture;
mod turning;
mod view;
mod words;

pub use body::CutCorner;
pub use dxf::to_dxf;
pub use error::{DrawingError, Result};
pub use figures::{Figures, metres};
pub use layout::SheetSettings;
pub use logo::{Logo, LogoError, MAX_LOGO_FILE};
pub use old::{OldParts, PartState, count_states, joined_state};
pub use part::{LengthRows, PartArrangement, SeenPart, part_sheet};
pub use pdf::to_pdf;
pub use plan::{
    Arrangement, Clip, Dimensions, Direction, Drawn, DrawnKind, Drilled, Edits, FastenerGaps,
    FastenerLook, FastenerShape, FastenersMeasured, FixingRow, FreeFastener, GridLine, HeightMark,
    InnerChain, LineFrom, MAX_GRID, MAX_PARTS, MAX_VIEWS, Marks, Near, NearPlaces, Note, Own,
    OwnAngle, OwnArea, OwnContent, OwnDimension, OwnFill, OwnForm, OwnLegs, OwnLetters, OwnLevel,
    OwnNote, OwnPen, OwnPicture, OwnPoint, OwnRound, OwnShape, OwnShows, OwnSign, OwnText, OwnTip,
    OwnWay, PermitSheet, Pitch, PlanFastener, PlanFasteners, PlanFixing, PlanInput, PlanPart,
    PlanSource, PlanSpot, PlanView, Ring, Round, Section, SeenEdge, SeenPlan, SheetHead, Shows,
    SignKind, SpotKind, Station, TEXT_HEIGHTS, Unit, ValueText, ViewPlace, WallFace, WholePlan,
    Writing, off_line, plan_lists, plan_sheet, plan_state, shared_sheet,
};
pub use row::{Blank, Feature, MAX_FEATURES, MAX_MESH, MAX_SIZE, MadeBy, OutlineEdge, PartRow};
pub use sheet::{
    Area, Dash, Fill, Language, Line, LineKind, NoRoom, Oddity, Orientation, Paper, Pen, Picture,
    Shade, Sheet, Text,
};
pub use svg::to_svg;
pub use table::{PrintedColumn, PrintedRow, PrintedTable, Side, table_sheets};
pub use things::{Beside, ByHand, Clash, Moves, OfRoom, SheetView, Thing, ThingKind, ViewPiece};
pub use title_data::{
    Change, Firm, LEAST_LARGE_ROW, MAX_OWN_LINES, ProjectText, Punch, TITLE_ROW, TITLE_WIDTH,
    TitleBlock, TitleCell, TitleError, TitleField, TitleForm, TitleKind, TitleRow,
};
pub use title_picture::title_picture;
pub use turning::{CornerKey, CutMoves, PartThen, Renamed};
