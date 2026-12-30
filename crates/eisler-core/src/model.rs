//! # Generic Vendor-Neutral PCB Data Model
//!
//! Every coordinate stored in [`BoardModel`] is normalized into **millimeters (mm)**
//! in standard right-handed board coordinates (+X right, +Y up when viewing TOP).
//!
//! The Web UI handles screen-space Y-inversion and BOTTOM-side horizontal mirroring
//! cleanly during rendering so all backend geometry, spatial queries, and MCP
//! reports share one unambiguous physical coordinate system.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Physical mounting side of a component, SMD pad, or silkscreen label on the PCB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum BoardSide {
    /// Primary component side (Layer 0 / TOP).
    Top,
    /// Secondary solder side (last copper layer / BOTTOM).
    Bottom,
}

impl BoardSide {
    /// Parses a case-insensitive side token (`"top"`, `"t"`, `"bot"`, `"bottom"`, `"b"`).
    pub fn parse_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "top" | "t" | "front" => Some(Self::Top),
            "bottom" | "bot" | "b" | "back" => Some(Self::Bottom),
            _ => None,
        }
    }

    /// Returns `"TOP"` or `"BOTTOM"` for display and API serialization.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Top => "TOP",
            Self::Bottom => "BOTTOM",
        }
    }
}

/// 2D point in board millimeters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

/// Axis-aligned 2D bounding box in board millimeters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BBox {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl Default for BBox {
    fn default() -> Self {
        Self::empty()
    }
}

impl BBox {
    /// Constructs an inverted sentinel box ready for incremental expansion via [`Self::expand_point`].
    pub fn empty() -> Self {
        Self {
            min_x: f64::INFINITY,
            min_y: f64::INFINITY,
            max_x: f64::NEG_INFINITY,
            max_y: f64::NEG_INFINITY,
        }
    }

    /// Returns `true` if at least one finite coordinate has been added to this box.
    pub fn is_valid(&self) -> bool {
        self.min_x.is_finite()
            && self.min_y.is_finite()
            && self.max_x.is_finite()
            && self.max_y.is_finite()
            && self.max_x >= self.min_x
            && self.max_y >= self.min_y
    }

    /// Expands this bounding box to include `(x, y)`.
    pub fn expand_point(&mut self, x: f64, y: f64) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        if x < self.min_x {
            self.min_x = x;
        }
        if y < self.min_y {
            self.min_y = y;
        }
        if x > self.max_x {
            self.max_x = x;
        }
        if y > self.max_y {
            self.max_y = y;
        }
    }

    /// Expands this bounding box to enclose another valid bounding box.
    pub fn expand_bbox(&mut self, other: &BBox) {
        if other.is_valid() {
            self.expand_point(other.min_x, other.min_y);
            self.expand_point(other.max_x, other.max_y);
        }
    }

    /// Horizontal span in millimeters (`0.0` if invalid).
    pub fn width(&self) -> f64 {
        if self.is_valid() {
            self.max_x - self.min_x
        } else {
            0.0
        }
    }

    /// Vertical span in millimeters (`0.0` if invalid).
    pub fn height(&self) -> f64 {
        if self.is_valid() {
            self.max_y - self.min_y
        } else {
            0.0
        }
    }

    /// Geometric center point in millimeters.
    pub fn center(&self) -> Point2D {
        if self.is_valid() {
            Point2D {
                x: (self.min_x + self.max_x) * 0.5,
                y: (self.min_y + self.max_y) * 0.5,
            }
        } else {
            Point2D::default()
        }
    }
}

/// Description of one copper layer discovered dynamically from the board stackup.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopperLayer {
    /// Zero-based copper stackup index (`0` is TOP, `N-1` is BOTTOM).
    pub index: usize,
    /// Layer name decoded from the board file (e.g. `"TOP"`, `"SGND"`, `"IN1"`, `"BOTTOM"`).
    pub name: String,
    /// True if this is the outer TOP copper layer.
    pub is_top: bool,
    /// True if this is the outer BOTTOM copper layer.
    pub is_bottom: bool,
    /// Heuristic flag indicating a ground or power plane layer (e.g., name contains GND/PWR/VCC).
    pub is_plane: bool,
}

/// Geometric silhouette of a component pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PadShape {
    Circle,
    Rect,
    Oval,
    Polygon,
}

/// A placed electrical pad belonging to a component pin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pad {
    /// Stable sequential index within [`BoardModel::pads`].
    pub id: u32,
    /// Pin identifier string (e.g. `"1"`, `"A1"`, `"BL10"`, `"GND"`).
    pub pin_number: String,
    /// Reference designator of the owning component (e.g. `"U1"`, `"R42"`).
    pub component_refdes: String,
    /// Connected electrical net name, if assigned (`None` for unconnected / NC pads).
    pub net_name: Option<String>,
    /// Primary mounting side of the component pad.
    pub side: BoardSide,
    /// True when the pad spans multiple copper layers via a plated drill barrel.
    pub is_through_hole: bool,
    /// World-space pad center X in millimeters.
    pub x: f64,
    /// World-space pad center Y in millimeters.
    pub y: f64,
    /// World-space pad width (X extent) in millimeters.
    pub width: f64,
    /// World-space pad height (Y extent) in millimeters.
    pub height: f64,
    /// Pad rotation in degrees (counter-clockwise).
    pub rotation_deg: f64,
    /// Geometric pad silhouette.
    pub shape: PadShape,
    /// Finished drill hole diameter in millimeters (`0.0` for pure SMD pads).
    pub drill_mm: f64,
}

/// A placed electronic component instance on the PCB.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Component {
    /// Stable sequential index within [`BoardModel::components`].
    pub id: u32,
    /// Reference designator / piece number (e.g. `"U6"`, `"C104"`, `"JP1"`).
    pub refdes: String,
    /// Component value / part spec (e.g. `"100nF 16V"`, `"TPS51225C"`, `"4.7k"`).
    pub part_value: String,
    /// Raw device / part definition name from the board file.
    pub device_name: String,
    /// Footprint / package name (e.g. `"QFN-20"`, `"R0402"`, `"FBGA-96"`).
    pub footprint: String,
    /// Physical side of the board where the component is soldered.
    pub side: BoardSide,
    /// World-space placement origin X in millimeters.
    pub x: f64,
    /// World-space placement origin Y in millimeters.
    pub y: f64,
    /// Placement rotation angle in degrees (counter-clockwise).
    pub rotation_deg: f64,
    /// World-space package bounding box in millimeters.
    pub bbox: BBox,
    /// Indices into [`BoardModel::pads`] belonging to this component.
    pub pad_indices: Vec<usize>,
}

/// An electrical net tying together pads, vias, copper tracks, and copper pours.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Net {
    /// Stable sequential index within [`BoardModel::nets`].
    pub id: u32,
    /// Net name (e.g. `"GND"`, `"+3V3_ALW"`, `"I2C1_SCL"`).
    pub name: String,
    /// Indices into [`BoardModel::pads`] connected to this net.
    pub pad_indices: Vec<usize>,
    /// Indices into [`BoardModel::vias`] connected to this net.
    pub via_indices: Vec<usize>,
    /// Indices into [`BoardModel::tracks`] belonging to this net.
    pub track_indices: Vec<usize>,
    /// Indices into [`BoardModel::pours`] belonging to this net.
    pub pour_indices: Vec<usize>,
}

/// A plated inter-layer via on the PCB.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Via {
    /// Stable sequential index within [`BoardModel::vias`].
    pub id: u32,
    /// Electrical net connected to this via, if any.
    pub net_name: Option<String>,
    /// Center X coordinate in millimeters.
    pub x: f64,
    /// Center Y coordinate in millimeters.
    pub y: f64,
    /// Outer copper annular ring diameter in millimeters.
    pub outer_diameter: f64,
    /// Inner drill hole diameter in millimeters.
    pub drill_diameter: f64,
    /// Starting copper layer index (0 = TOP).
    pub start_layer: usize,
    /// Ending copper layer index (N-1 = BOTTOM for through-vias).
    pub end_layer: usize,
}

/// Straight copper line segment on a layer.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TrackSegment {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    /// Trace stroke width in millimeters.
    pub width: f64,
}

/// Circular copper arc segment on a layer.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TrackArc {
    /// Arc circle center X in millimeters.
    pub cx: f64,
    /// Arc circle center Y in millimeters.
    pub cy: f64,
    /// Arc radius in millimeters.
    pub radius: f64,
    /// Starting angle in radians (standard mathematical CCW from +X).
    pub start_angle_rad: f64,
    /// Ending angle in radians (standard mathematical CCW from +X).
    pub end_angle_rad: f64,
    /// True if the arc sweeps counter-clockwise from start to end.
    pub ccw: bool,
    /// Trace stroke width in millimeters.
    pub width: f64,
}

/// A routed copper trace chain on a specific copper layer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopperTrack {
    /// Copper stackup layer index (`0..layers.len()`).
    pub layer_index: usize,
    /// Electrical net associated with this copper trace, if assigned.
    pub net_name: Option<String>,
    /// Straight segments composing the trace.
    pub segments: Vec<TrackSegment>,
    /// Circular arcs composing the trace.
    pub arcs: Vec<TrackArc>,
}

/// A copper pour / filled polygon shape boundary on a copper layer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopperPour {
    /// Copper stackup layer index (`0..layers.len()`).
    pub layer_index: usize,
    /// Electrical net associated with this copper pour, if assigned.
    pub net_name: Option<String>,
    /// Boundary line segments of the pour polygon.
    pub outline_segments: Vec<TrackSegment>,
    /// Boundary arc segments of the pour polygon.
    pub outline_arcs: Vec<TrackArc>,
    /// Axis-aligned bounding box for quick viewport culling.
    pub bbox: BBox,
}

/// Primitive curve along the PCB mechanical board outline.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum OutlineSegment {
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    },
    Arc {
        cx: f64,
        cy: f64,
        radius: f64,
        start_angle_rad: f64,
        end_angle_rad: f64,
        ccw: bool,
    },
}

/// Silkscreen or assembly text annotation decoded from the board.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SilkText {
    pub text: String,
    pub side: BoardSide,
    pub x: f64,
    pub y: f64,
    pub height_mm: f64,
    pub rotation_deg: f64,
}

/// Diagnostic statistics produced by the binary parser for auditability and testing.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParseStats {
    /// Exact input `.brd` byte length.
    pub file_size_bytes: usize,
    /// Total bytes cleanly accounted for by the parser (100% on valid files).
    pub bytes_parsed: usize,
    /// Detected binary format generation label (e.g. `"V17.2 (0x00140400)"`).
    pub format_version: String,
    /// Histogram of raw binary record opcodes encountered (e.g. `"0x07" -> 2592`).
    pub raw_record_counts: BTreeMap<String, usize>,
    /// Placed component pads (`x32` records attached to placed footprints).
    pub placed_pad_count: usize,
    /// Footprint library template pads (`x32` records attached to footprint defs).
    pub template_pad_count: usize,
    /// Total pad records (`placed + template`).
    pub total_x32_count: usize,
    /// Count of electrical nets that connect at least two endpoints (pads/vias/tracks).
    pub connected_net_count: usize,
}

/// Complete read-only in-memory representation of a parsed PCB layout.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardModel {
    /// Friendly name of the loaded board (filename stem).
    pub board_name: String,
    /// Source file or project archive path supplied by the user.
    pub source_path: String,
    /// Companion files discovered inside a `.zip` or project directory (e.g., `.brd`, `.jrl`, `.pdf`).
    pub discovered_files: Vec<String>,
    /// Overall board bounding box in millimeters (from outline or component extents).
    pub bbox: BBox,
    /// Dynamically discovered copper layers in stackup order.
    pub layers: Vec<CopperLayer>,
    /// Mechanical board outline primitives.
    pub outline: Vec<OutlineSegment>,
    /// Placed components sorted cleanly by reference designator.
    pub components: Vec<Component>,
    /// Placed component pads across the board.
    pub pads: Vec<Pad>,
    /// Electrical nets with cross-referenced pad/via/track/pour indices.
    pub nets: Vec<Net>,
    /// Inter-layer vias.
    pub vias: Vec<Via>,
    /// Copper tracks grouped by trace chain.
    pub tracks: Vec<CopperTrack>,
    /// Copper pours / filled shapes.
    pub pours: Vec<CopperPour>,
    /// Board silkscreen and assembly annotations.
    pub texts: Vec<SilkText>,
    /// Parser byte-coverage and record-count telemetry (strictly local, never transmitted).
    pub stats: ParseStats,

    /// Fast case-insensitive lookup: `UPPERCASE_REFDES -> index in components`.
    #[serde(skip)]
    pub component_by_refdes: HashMap<String, usize>,
    /// Fast case-insensitive lookup: `UPPERCASE_NET -> index in nets`.
    #[serde(skip)]
    pub net_by_name: HashMap<String, usize>,
}

impl BoardModel {
    /// Rebuilds the internal `HashMap` indices for O(1) lookup by RefDes and Net Name.
    pub fn rebuild_indices(&mut self) {
        self.component_by_refdes.clear();
        self.component_by_refdes.reserve(self.components.len());
        for (idx, comp) in self.components.iter().enumerate() {
            self.component_by_refdes
                .insert(comp.refdes.to_ascii_uppercase(), idx);
        }

        self.net_by_name.clear();
        self.net_by_name.reserve(self.nets.len());
        for (idx, net) in self.nets.iter().enumerate() {
            self.net_by_name.insert(net.name.to_ascii_uppercase(), idx);
        }
    }

    /// Looks up a component by RefDes (case-insensitive).
    pub fn find_component(&self, refdes: &str) -> Option<&Component> {
        let key = refdes.trim().to_ascii_uppercase();
        self.component_by_refdes
            .get(&key)
            .and_then(|&idx| self.components.get(idx))
    }

    /// Looks up a net by exact name (case-insensitive).
    pub fn find_net(&self, net_name: &str) -> Option<&Net> {
        let key = net_name.trim().to_ascii_uppercase();
        self.net_by_name
            .get(&key)
            .and_then(|&idx| self.nets.get(idx))
    }

    /// Produces a compact metadata summary for the TopBar, REST API, and MCP `get_board_summary`.
    pub fn summary(&self) -> BoardSummary {
        let top_components = self
            .components
            .iter()
            .filter(|c| c.side == BoardSide::Top)
            .count();
        let bottom_components = self.components.len().saturating_sub(top_components);
        let track_segment_count: usize = self
            .tracks
            .iter()
            .map(|t| t.segments.len() + t.arcs.len())
            .sum();

        BoardSummary {
            board_name: self.board_name.clone(),
            source_path: self.source_path.clone(),
            format_version: self.stats.format_version.clone(),
            width_mm: (self.bbox.width() * 100.0).round() / 100.0,
            height_mm: (self.bbox.height() * 100.0).round() / 100.0,
            bbox: self.bbox,
            layers: self.layers.clone(),
            component_count: self.components.len(),
            top_component_count: top_components,
            bottom_component_count: bottom_components,
            pad_count: self.pads.len(),
            total_pad_records: self.stats.total_x32_count,
            net_count: self.nets.len(),
            connected_net_count: self.stats.connected_net_count,
            via_count: self.vias.len(),
            track_count: self.tracks.len(),
            track_segment_count,
            pour_count: self.pours.len(),
            outline_segment_count: self.outline.len(),
            discovered_files: self.discovered_files.clone(),
            bytes_parsed: self.stats.bytes_parsed,
            file_size_bytes: self.stats.file_size_bytes,
        }
    }

    /// Builds the full geometry payload transmitted over local HTTP to the Web UI Canvas2D renderer.
    pub fn to_render_payload(&self) -> RenderPayload {
        RenderPayload {
            summary: self.summary(),
            outline: self.outline.clone(),
            components: self.components.clone(),
            pads: self.pads.clone(),
            vias: self.vias.clone(),
            tracks: self.tracks.clone(),
            pours: self.pours.clone(),
            texts: self.texts.clone(),
        }
    }
}

/// High-level board overview returned by `/api/summary` and MCP `get_board_summary`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardSummary {
    pub board_name: String,
    pub source_path: String,
    pub format_version: String,
    pub width_mm: f64,
    pub height_mm: f64,
    pub bbox: BBox,
    pub layers: Vec<CopperLayer>,
    pub component_count: usize,
    pub top_component_count: usize,
    pub bottom_component_count: usize,
    pub pad_count: usize,
    pub total_pad_records: usize,
    pub net_count: usize,
    pub connected_net_count: usize,
    pub via_count: usize,
    pub track_count: usize,
    pub track_segment_count: usize,
    pub pour_count: usize,
    pub outline_segment_count: usize,
    pub discovered_files: Vec<String>,
    pub bytes_parsed: usize,
    pub file_size_bytes: usize,
}

/// Complete rendering dataset sent to the browser Web UI upon board load.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderPayload {
    pub summary: BoardSummary,
    pub outline: Vec<OutlineSegment>,
    pub components: Vec<Component>,
    pub pads: Vec<Pad>,
    pub vias: Vec<Via>,
    pub tracks: Vec<CopperTrack>,
    pub pours: Vec<CopperPour>,
    pub texts: Vec<SilkText>,
}
