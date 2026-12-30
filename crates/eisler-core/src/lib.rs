//! # `eisler-core` — Clean-Room PCB Layout Reader & Query Engine
//!
//! Named in tribute to **Paul Eisler** (1907–1992), inventor of the modern etched
//! printed circuit board.
//!
//! This crate is 100% independent, read-only, and clean-room implemented in Rust:
//! - [`model`]: Generic, vendor-neutral PCB geometry and connectivity model
//!   (layers, board outline, components, pads, nets, vias, copper tracks, pours, and text).
//! - [`formats`]: Format auto-detection trait, clean-room binary `.brd` reader
//!   (v16.0–v17.5+), and a synthetic binary `.brd` writer for self-contained tests
//!   and reference demonstration boards.
//! - [`project`]: Generic loader supporting single `.brd` files, `.zip` archives
//!   with nested boardview project structures (extracted strictly in memory), and
//!   local project directories.
//! - [`spatial`]: R-tree spatial index (`rstar`) providing `O(log N)` hit-testing
//!   for mouse hover/clicks and radial proximity queries.
//! - [`query`]: High-level search, component pinout, grouped net membership,
//!   proximity search, and heuristic power-landmark inspection.

pub mod formats;
pub mod model;
pub mod project;
pub mod query;
pub mod spatial;

pub use model::{
    BBox, BoardModel, BoardSide, BoardSummary, Component, CopperLayer, CopperPour, CopperTrack,
    Net, OutlineSegment, Pad, PadShape, ParseStats, Point2D, RenderPayload, SilkText, TrackArc,
    TrackSegment, Via,
};
pub use project::{load_project_from_bytes, load_project_from_path, LoadedProject, ProjectError};
pub use query::{
    ComponentDetails, ComponentHit, ComponentPinRow, NetDetails, NetMemberGroup, NetSummary,
    PowerLandmark, PowerLandmarksReport,
};
pub use spatial::{HitTarget, SpatialIndex};
