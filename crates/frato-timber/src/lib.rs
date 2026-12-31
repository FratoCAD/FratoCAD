//! The timber model of FratoCAD: elements, joints and the parts they describe.
//!
//! The crate holds no solids. A [`Part`] is a blank [`frato_geom::Shape`] plus an ordered list of
//! [`frato_geom::Cut`]s in the element's local frame; the kernel adapter evaluates them. Joints
//! are objects of their own that refer to elements by id, so moving an element changes the
//! result without editing the joint. Lengths are millimetres, angles radians, Z is up.

mod anchor;
mod beside;
mod body;
mod body_axes;
mod bound;
pub mod brace;
mod bridle;
mod chamfer;
mod converting;
mod copies;
pub mod crossing;
mod dovetail;
mod edge_profile;
mod element;
mod ends;
mod error;
mod faces;
pub mod fastener;
mod fastener_sizes;
#[cfg(test)]
mod fastener_tests;
mod finished;
mod geometry;
mod head;
mod in_the_open;
mod joint;
pub mod line;
mod messages;
mod model;
mod part;
mod peg;
mod pieces;
mod place;
mod recess;
mod remains;
pub mod screw_rows;
mod seats;
mod settle;
mod solve;
mod spans;
mod splice;
mod stayed;
mod steel;
mod steel_profile;
#[cfg(test)]
mod steel_tests;
mod step;
mod strain;
mod stretch;
pub mod suggest;
#[cfg(test)]
mod suggest_tests;
mod tenon;
#[cfg(test)]
mod tests;
mod visible;
pub mod wood;

pub use anchor::Anchor;
pub use beside::{Beside, Edge};
pub use body::Body;
pub use body_axes::stays_with_axes;
pub use bound::{Binding, Bound, BoundTo, Lie, Stop as EdgeStop, Turned};
pub use brace::BRACE_ANGLES;
pub use chamfer::{CHAMFER_ANGLES, Chamfer};
pub use copies::{Outward, Spread};
pub use edge_profile::EdgeProfile;
pub use element::{
    Attributes, Element, ElementId, Kind, MAX_COORDINATE, MAX_DIMENSION, Role, Section,
};
pub use ends::KeptCut;
pub use error::{ModelError, Result};
pub use fastener::{
    Axes, Fastener, FastenerGroup, FastenerKind, FastenerParts, PlacedPlate, Placement, Plate,
    ScrewHead, Shaft, Sink, Slot, SlotIn, Washers,
};
pub use fastener_sizes::{ScrewSize, ThreadSize, WasherSize, usual_at_least};
pub use finished::Finished;
pub use geometry::OVERSHOOT;
pub use head::{HEAD_STROKE, Head, HeadFace, HeadShape};
pub use in_the_open::{InTheOpen, is_near_in_line};
pub use joint::{
    Birdsmouth, Bridle, Dovetail, Drilling, End, EndCut, FLANK_ANGLES, Face, HalfLap, Joint,
    JointId, JointParams, MAX_END_ANGLE, Notch, PlaneCut, RidgeCut, Splice, SpliceKind, Step,
    StepKind, Tenon, TenonDirection, TenonShape, Trim,
};
pub use model::{Copies, Model, Removed};
pub use part::{CutPlace, HoldingScrew, IssueKind, JointIssue, Part, PartCut};
pub use peg::TenonFlat;
pub use pieces::FurtherPiece;
pub use recess::{Counted, Recess, RecessMeasures, RecessSide};
pub use remains::{KeptRows, PassedBy};
pub use steel::{Bracket, Fold, Hanger, HangerSizes, PlacedSteel, SteelKind};
pub use steel_profile::{NoProfile, SteelProfile};
pub use strain::{Depth, Misfit, Strained};
pub use stretch::{Left, Side, Slope, Stretch, Stretched};
pub use tenon::{TenonPlace, strokes as tenon_strokes};
pub use visible::{Emptied, Need};
