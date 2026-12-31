//! Roofs over a building outline: the surfaces and their lines ([`solve`]), the timbers that carry
//! them ([`frame`]), the layers on, between and below these ([`cover`]), and all of it in elements that can be
//! carried if that is wanted ([`divide`], [`elements`]).
//!
//! Pure calculation in millimetres and radians, Z up. Behaviour and decisions are in
//! `docs/specs/roof.md`. The crate knows neither the timber model nor the kernel, the session or the
//! window.

mod back;
mod bearing;
mod dividing;
mod division;
mod dormer_roofs;
mod dormers;
mod error;
mod faces;
mod framing;
mod front;
mod joints;
mod layers;
mod meeting;
mod openings;
mod plan;
mod roof;
mod roof_ends;
mod rules;
mod spread;
mod stick;
mod timbers;

pub use bearing::{Bearing, LONGEST_END, bearings};
pub use dividing::{
    Wanted, divide, free_places, in_the_way, sides_alike, sides_may_differ, way_out,
};
pub use division::{
    Divided, Division, ElementJoint, InWay, Joint, JointName, RoofElement, Room, Weights, elements,
};
pub use dormer_roofs::{DormerRoof, dormer_roof};
pub use dormers::{Dormer, DormerKind, DormerShape, LEAST_BEND, dormer_shape};
pub use error::{Gap, Hand, Measure, Note, Obstacle, Result, RoofError, WayOut};
pub use framing::{
    Around, BackPart, Connection, CutReason, End, Face, Framing, Key, Member, OpeningPart, Role,
    Row, Slope, TieSite, TrimmerEnd, What, frame, frame_around,
};
pub use layers::{
    BattenCourses, BattenPiece, BattenRows, Battens, Boards, Ceiling, Covering, Filling, Gauge,
    LaidOn, LayerBatten, LayerPlace, LayerSheet, LayerSum, MAX_LAYERS, RoofLayers, cover, cover_on,
};
pub use meeting::{
    Abutment, Cladding, Cover, MAX_ABUTMENTS, Meeting, Over, Slant, ValleyBoard, meet,
};
pub use openings::{MAX_OPENINGS, Opening, OpeningKind};
pub use plan::{
    Break, Eaves, Loop, MAX_PITCH, MAX_SIDES, MIN_CORNER, MIN_PITCH, MIN_SIDE, RoofPlan, Side,
    eaves_height,
};
pub use roof::{Line, LineKind, Roof, Surface, solve};
pub use rules::{
    CollarTies, EavesCut, FramingRules, MAX_MEMBERS, OwnSection, PurlinPlace, RidgeTimber, Section,
    Spacing, StartEdge, TieHeight, TieJoint, TieKind, TieLayout, TrimmerJoint,
};
