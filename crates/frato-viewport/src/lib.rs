//! 3D viewport for FratoCAD. It knows meshes and frames, not the kernel and not the timber model.
//!
//! - [`Scene`] holds the items to draw and what stands beside them: small parts, aids, notes and the
//!   section. A picture without a window needs nothing else, so it shows all of it, too.
//! - [`Camera`] is an orbit camera, Z up, perspective or parallel.
//! - [`Scene::pick`] and [`snap`] work on the CPU.
//! - [`Renderer`] draws with wgpu; [`widget::show`] puts it in an egui panel and reports events.

pub mod aids;
pub mod axes;
pub mod camera;
mod can;
mod corner;
mod cut;
mod flight;
mod foam;
mod labels;
pub mod lasso;
pub mod measure;
pub mod notes;
pub mod overlay;
pub mod parts;
pub mod picking;
pub mod point_input;
pub mod primitives;
mod reaching;
pub mod scene;
pub mod section;
mod shared;
pub mod snapping;
pub mod theme;

pub use frato_materials::Filling;

pub use aids::{Aid, AidColor, AidId, AidShape, LineStyle};
pub use axes::{AxisColours, PartAxes, part_with_axes};
pub use camera::{Camera, Projection, Ray, StandardView};
pub use can::CanView;
pub use foam::{Foam, Nozzle};
pub use notes::{Caption, Dimension, Marker, NoteId, millimetres};
pub use parts::{Part, PartId};
pub use picking::{Hit, Target, TargetHit, TargetQuery};
pub use reaching::{EdgeUnder, edge_under, edge_within, face_outline, face_under, light_edge};
pub use scene::{Entry, Highlight, ItemId, Material, Scene, SceneItem};
pub use section::Section;
pub use snapping::{Snap, SnapKind, SnapKinds, SnapQuery, snap};
pub use theme::Theme;
pub mod geometry;
pub mod gpu;
pub mod input;
pub mod render;
pub mod report;

pub use gpu::{GpuContext, GpuError};
pub use input::{Button, ButtonRole, DragAction, Language, MouseScheme, SelectMode};
pub use point_input::{LockDirection, PointInput, ResolvedPoint, point_at_distance, resolve_point};
pub use render::{DisplayMode, RenderView, Renderer, Shading};
pub use report::{EdgeRef, PickReport, pick_report};
pub mod widget;
pub mod workplane;
pub use lasso::{
    LassoDraw, LassoKind, LassoMode, LassoShape, crossing, lasso_select, mode_for_drag,
};
pub use measure::{
    Angle, Distance, Measurement, Picked, angle_between, angle_between_edges, angle_between_faces,
    distance, distance_in_plane, face_area, face_normal, measure,
};
pub use widget::{TargetClick, ViewportEvent, ViewportOutput, ViewportState, show};
pub use workplane::{NamedPlane, WorkPlane};
