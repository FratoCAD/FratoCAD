//! Framed walls as a pure calculation.
//!
//! [`build`] takes a [`WallSet`] (base lines, build-ups, openings, rules) and returns a
//! [`WallOutput`]: timber members with frames and sections, sheets as flat regions, the
//! connections between members and sums per wall. The crate knows no session, no kernel and no
//! window; commands feed it and turn the answer into elements. The behaviour is described in
//! `docs/specs/wall.md`.
//!
//! The same input always gives the same parts in the same order, and every part has a key that
//! depends only on its wall, layer and place (`w2/l1/stud5`, `w2/l1/o3/jack-left`), so a changed
//! wall can replace its parts and keep their numbers. Lengths are millimetres, Z is up.

mod battens;
mod build;
mod builder;
mod connect;
mod cutting;
mod detail;
mod drawn;
mod edge;
mod error;
mod fields;
mod fitting;
mod fixing;
mod frame;
mod junction;
mod level;
mod model;
mod oblique;
mod output;
mod overlap;
mod panel;
mod place;
mod segment;
#[cfg(test)]
mod tests;

pub use build::{
    MAX_MEMBERS, MAX_OPENINGS, MAX_WALLS, boards_stand, build, build_with, check_rules, covered,
    footprint, junctions, usual_density,
};
pub use cutting::{
    Cause, Cut, Cuts, Cutting, Laid, Limits, Load, MAX_BY_LIMIT, MAX_JOINTS, MAX_ROUNDS, Missed,
    SHORTEST_ELEMENT, Weighed, has_room, is_over, lighter, membranes, too_heavy,
};
pub use detail::{
    Backing, BuildUp, Chosen, CornerRules, Details, ElementLimits, EndRules, FootBatten, GroupMark,
    JointRules, OpeningRules, PlateRules, RaftersAtJoint, RoofJointRules, Runs, ScrewBore,
    ScrewHead, ScrewRule, Situation, TeeRules,
};
pub use drawn::{
    Direction, Drawn, DrawnPart, Held, Hold, Line, Lines, MAX_DRAWN, Spacing, Span, Spot, Spread,
    Way,
};
pub use error::{Result, WallError};
pub use fields::{Field, Fields, opening_fields};
pub use fitting::{CornerSpots, corner_spots, joint_spot, opening_spot};
pub use fixing::{
    Beyond, Fastened, Fastener, Fixing, FixingFault, FixingKind, FixingRow, MAX_CORNERS,
    MAX_PLACES, ON_SITE, RowPlace, SiteFixing, Stands, Support, fasten,
};
pub use junction::ends_in;
pub use level::{at_junction, foot_at, is_one_level};
pub use model::{
    BattenRules, Cross, FramingRules, InnerEnds, Layer, LayerRole, LengthBy, Neighbour, Notch,
    Opening, OpeningId, OpeningKind, PanelRules, Reach, RoofCut, RunThrough, Side, Skirt, Stand,
    StandPart, StartEdge, StoreyLap, TooCloseAction, Wall, WallId, WallJoint, WallSet,
};
pub use output::{
    Bevel, Connection, ConnectionKind, Doubt, DrawnNote, EdgeNote, Junction, JunctionKind,
    LayerSums, Member, MemberCut, MemberEnd, MemberRole, Panel, RectSection, SegmentNote,
    WallOutput, WallSegment, WallSums,
};
pub use overlap::{Overlap, overlaps};
pub use panel::{row_boundaries, row_joints};
