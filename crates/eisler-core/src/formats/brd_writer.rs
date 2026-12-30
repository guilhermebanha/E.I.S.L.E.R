//! # Clean-Room Synthetic Binary `.brd` Encoder (V17.2)
//!
//! Emits a 100% valid, spec-compliant binary `.brd` file (magic `0x00140400`,
//! internal resolution `0.01 mil = 0.000254 mm`) from high-level geometry &
//! connectivity specifications.
//!
//! Used for:
//! 1. Self-contained public unit tests inside `eisler-core` (zero reliance on
//!    external or proprietary board files).
//! 2. Generating the invented, electrically coherent reference motherboard
//!    (`examples/eisler-atlas-m1.brd`) shipped in the public repository.

use std::collections::HashMap;

use crate::model::{BoardSide, PadShape};

/// Internal units per millimeter (`1 unit = 0.000254 mm` -> `1 mm = 3937.007874... units`).
const UNITS_PER_MM: f64 = 100_000.0 / 25.4;

/// Converts millimeters into signed 32-bit internal board units.
#[inline]
fn mm_to_units(mm: f64) -> i32 {
    (mm * UNITS_PER_MM).round() as i32
}

/// Converts a double-precision coordinate to mixed-endian swapped `f64` bytes for `x01` arcs.
fn push_swapped_f64(buf: &mut Vec<u8>, val: f64) {
    let bits = val.to_bits();
    let hi = (bits >> 32) as u32;
    let lo = (bits & 0xFFFF_FFFF) as u32;
    buf.extend_from_slice(&hi.to_le_bytes());
    buf.extend_from_slice(&lo.to_le_bytes());
}

/// Specification for one pad on a synthetic component.
#[derive(Debug, Clone)]
pub struct SynthPinSpec {
    pub pin_number: String,
    /// Local X offset relative to component center in mm (before rotation/mirroring).
    pub local_x_mm: f64,
    /// Local Y offset relative to component center in mm (before rotation/mirroring).
    pub local_y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub shape: PadShape,
    /// Non-zero drill diameter marks a through-hole padstack.
    pub drill_mm: f64,
    /// Electrical net name (`None` for unconnected / NC).
    pub net_name: Option<String>,
}

/// Specification for one placed component on a synthetic board.
#[derive(Debug, Clone)]
pub struct SynthComponentSpec {
    pub refdes: String,
    pub part_value: String,
    pub device_name: String,
    pub footprint: String,
    pub side: BoardSide,
    pub x_mm: f64,
    pub y_mm: f64,
    pub rotation_deg: f64,
    /// Local package outline width in mm.
    pub body_w_mm: f64,
    /// Local package outline height in mm.
    pub body_h_mm: f64,
    pub pins: Vec<SynthPinSpec>,
}

/// Specification for one inter-layer via on a synthetic board.
#[derive(Debug, Clone)]
pub struct SynthViaSpec {
    pub net_name: String,
    pub x_mm: f64,
    pub y_mm: f64,
    pub outer_mm: f64,
    pub drill_mm: f64,
}

/// Specification for one routed polyline copper track on a synthetic board.
#[derive(Debug, Clone)]
pub struct SynthTrackSpec {
    pub layer_index: usize,
    pub net_name: String,
    pub width_mm: f64,
    /// Ordered waypoints `(x_mm, y_mm)`; consecutive pairs emit straight copper segments.
    pub points_mm: Vec<(f64, f64)>,
}

/// Specification for a rectangular or polygonal copper pour on a synthetic board.
#[derive(Debug, Clone)]
pub struct SynthPourSpec {
    pub layer_index: usize,
    pub net_name: String,
    /// Closed polygon vertices `(x_mm, y_mm)` in order.
    pub polygon_mm: Vec<(f64, f64)>,
}

/// Specification for silkscreen text on a synthetic board.
#[derive(Debug, Clone)]
pub struct SynthTextSpec {
    pub text: String,
    pub side: BoardSide,
    pub x_mm: f64,
    pub y_mm: f64,
}

/// Complete high-level blueprint for encoding a synthetic binary `.brd` file.
#[derive(Debug, Clone)]
pub struct SyntheticBoardSpec {
    pub layers: Vec<String>,
    /// Closed board outline vertices `(x_mm, y_mm)` in order.
    pub outline_polygon_mm: Vec<(f64, f64)>,
    pub components: Vec<SynthComponentSpec>,
    pub vias: Vec<SynthViaSpec>,
    pub tracks: Vec<SynthTrackSpec>,
    pub pours: Vec<SynthPourSpec>,
    pub texts: Vec<SynthTextSpec>,
}

/// Simple sequential arena key allocator mimicking 4-byte-word arena addresses.
struct KeyAlloc {
    next: u32,
}

impl KeyAlloc {
    fn new() -> Self {
        Self { next: 0xA300_0100 }
    }

    fn alloc(&mut self, bytes: usize) -> u32 {
        let key = self.next;
        let words = ((bytes + 3) / 4).max(4) as u32;
        self.next = self.next.wrapping_add(words + 1);
        key
    }
}

/// Interned string table writer for the `0x1200` string section.
struct StringTable {
    entries: Vec<(u32, String)>,
    lookup: HashMap<String, u32>,
    next_id: u32,
}

impl StringTable {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            lookup: HashMap::new(),
            next_id: 0x14F0_0001,
        }
    }

    fn intern(&mut self, s: &str) -> u32 {
        if let Some(&id) = self.lookup.get(s) {
            return id;
        }
        let id = self.next_id;
        let stride = (s.len() as u32 + 4) & !3;
        self.next_id = self.next_id.wrapping_add(stride.max(4));
        self.lookup.insert(s.to_string(), id);
        self.entries.push((id, s.to_string()));
        id
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (id, s) in &self.entries {
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(s.as_bytes());
            out.push(0);
            let pad = (4 - ((s.len() + 1) % 4)) % 4;
            out.extend(std::iter::repeat_n(0u8, pad));
        }
        out
    }
}

/// Encodes a [`SyntheticBoardSpec`] into a complete, valid V17.2 binary `.brd` byte vector.
pub fn encode_synthetic_brd(spec: &SyntheticBoardSpec) -> Vec<u8> {
    let mut keys = KeyAlloc::new();
    let mut strs = StringTable::new();
    let mut records: Vec<u8> = Vec::with_capacity(65_536);

    let layer_count = spec.layers.len().max(2);

    // ------------------------------------------------------------------
    // 1. Collect all distinct net names across pins, vias, tracks, pours
    // ------------------------------------------------------------------
    let mut net_names: Vec<String> = Vec::new();
    let mut net_name_to_x1b: HashMap<String, u32> = HashMap::new();
    let mut net_name_to_x04: HashMap<String, u32> = HashMap::new();

    let mut register_net = |name: &str, keys: &mut KeyAlloc| {
        if !name.is_empty() && !net_name_to_x1b.contains_key(name) {
            let x1b_k = keys.alloc(60);
            let x04_k = keys.alloc(20);
            net_name_to_x1b.insert(name.to_string(), x1b_k);
            net_name_to_x04.insert(name.to_string(), x04_k);
            net_names.push(name.to_string());
        }
    };

    for c in &spec.components {
        for pin in &c.pins {
            if let Some(ref net) = pin.net_name {
                register_net(net, &mut keys);
            }
        }
    }
    for v in &spec.vias {
        register_net(&v.net_name, &mut keys);
    }
    for t in &spec.tracks {
        register_net(&t.net_name, &mut keys);
    }
    for p in &spec.pours {
        register_net(&p.net_name, &mut keys);
    }

    // ------------------------------------------------------------------
    // 2. Emit x2A Copper Layer Stackup Table
    // ------------------------------------------------------------------
    {
        let x2a_size = 8 + spec.layers.len() * 12;
        let x2a_key = keys.alloc(x2a_size);
        let mut rec = Vec::with_capacity(x2a_size);
        rec.extend_from_slice(&[0x2A, 0x00]);
        rec.extend_from_slice(&(spec.layers.len() as u16).to_le_bytes());
        for (i, lname) in spec.layers.iter().enumerate() {
            let sid = strs.intern(lname);
            rec.extend_from_slice(&sid.to_le_bytes());
            let flags: u32 = if i == 0 {
                0x0008_8000
            } else if i + 1 == spec.layers.len() {
                0x0010_8000
            } else {
                0x0000_8000
            };
            rec.extend_from_slice(&flags.to_le_bytes());
            rec.extend_from_slice(&0u32.to_le_bytes());
        }
        rec.extend_from_slice(&x2a_key.to_le_bytes());
        records.extend_from_slice(&rec);
    }

    // ------------------------------------------------------------------
    // 3. Emit x1B Net Definitions & x04 Net Assignment Records
    // ------------------------------------------------------------------
    for (idx, nname) in net_names.iter().enumerate() {
        let x1b_key = net_name_to_x1b[nname];
        let x04_key = net_name_to_x04[nname];
        let next_x1b = net_names
            .get(idx + 1)
            .map(|n| net_name_to_x1b[n])
            .unwrap_or(0);
        let name_sid = strs.intern(nname);

        // x1B (60 bytes)
        let mut r1b = [0u8; 60];
        r1b[0] = 0x1B;
        r1b[4..8].copy_from_slice(&x1b_key.to_le_bytes());
        r1b[8..12].copy_from_slice(&next_x1b.to_le_bytes());
        r1b[12..16].copy_from_slice(&name_sid.to_le_bytes());
        r1b[28..32].copy_from_slice(&x04_key.to_le_bytes());
        records.extend_from_slice(&r1b);

        // x04 (20 bytes): +8 points to x1B
        let mut r04 = [0u8; 20];
        r04[0] = 0x04;
        r04[4..8].copy_from_slice(&x04_key.to_le_bytes());
        r04[8..12].copy_from_slice(&x1b_key.to_le_bytes());
        r04[12..16].copy_from_slice(&x1b_key.to_le_bytes());
        records.extend_from_slice(&r04);
    }

    // ------------------------------------------------------------------
    // 4. Emit Reusable Padstacks (`x1C`) deduplicated by (shape, w, h, drill)
    // ------------------------------------------------------------------
    let mut padstack_cache: HashMap<(u8, i32, i32, i32), u32> = HashMap::new();
    let mut emit_padstack = |shape: PadShape,
                             w_mm: f64,
                             h_mm: f64,
                             drill_mm: f64,
                             keys: &mut KeyAlloc,
                             strs: &mut StringTable,
                             records: &mut Vec<u8>|
     -> u32 {
        let scode: u8 = match shape {
            PadShape::Circle => 0x02,
            PadShape::Oval => 0x04,
            PadShape::Rect => 0x06,
            PadShape::Polygon => 0x06,
        };
        let wu = mm_to_units(w_mm).max(100);
        let hu = mm_to_units(h_mm).max(100);
        let du = mm_to_units(drill_mm).max(0);
        let cache_key = (scode, wu, hu, du);
        if let Some(&k) = padstack_cache.get(&cache_key) {
            return k;
        }

        let n_layers: usize = if du > 0 { layer_count } else { 1 };
        let sz = 948 + n_layers * 144;
        let ps_key = keys.alloc(sz);
        let ps_name = strs.intern(&format!("PS_{scode}_{wu}_{hu}_{du}"));

        let mut rec = vec![0u8; sz];
        rec[0] = 0x1C;
        rec[4..8].copy_from_slice(&ps_key.to_le_bytes());
        rec[12..16].copy_from_slice(&ps_name.to_le_bytes());
        rec[0x2C..0x30].copy_from_slice(&(n_layers as u32).to_le_bytes());
        rec[0x40..0x44].copy_from_slice(&du.to_le_bytes());
        // Regular pad definition at +0xC0: shape code, 0, width, height
        rec[0xC0..0xC4].copy_from_slice(&(scode as u32).to_le_bytes());
        rec[0xC8..0xCC].copy_from_slice(&wu.to_le_bytes());
        rec[0xCC..0xD0].copy_from_slice(&hu.to_le_bytes());
        records.extend_from_slice(&rec);

        padstack_cache.insert(cache_key, ps_key);
        ps_key
    };

    // ------------------------------------------------------------------
    // 5. Emit Components (`x06`, `x03` VALUE, `x07`, `x2B`, `x2D`, `x0D`, `x32`)
    // ------------------------------------------------------------------
    for comp in &spec.components {
        let x06_key = keys.alloc(40);
        let x07_key = keys.alloc(48);
        let x2b_key = keys.alloc(76);
        let x2d_key = keys.alloc(72);

        let dev_sid = strs.intern(&comp.device_name);
        let fp_sid = strs.intern(&comp.footprint);
        let ref_sid = strs.intern(&comp.refdes);

        // x06 Component Definition (40 bytes)
        let mut r06 = [0u8; 40];
        r06[0] = 0x06;
        r06[2] = 0x02;
        r06[4..8].copy_from_slice(&x06_key.to_le_bytes());
        r06[12..16].copy_from_slice(&dev_sid.to_le_bytes());
        r06[16..20].copy_from_slice(&fp_sid.to_le_bytes());
        r06[20..24].copy_from_slice(&x07_key.to_le_bytes());
        records.extend_from_slice(&r06);

        // x03 VALUE property (subtype 0x0002, vt 0x68 inline string) attached to x06
        if !comp.part_value.is_empty() {
            let val_bytes = comp.part_value.as_bytes();
            let slen = val_bytes.len() + 1; // include NUL
            let padded = (slen + 3) & !3;
            let x03_sz = 24 + padded;
            let x03_key = keys.alloc(x03_sz);
            let mut r03 = vec![0u8; x03_sz];
            r03[0] = 0x03;
            r03[2..4].copy_from_slice(&0x0002u16.to_le_bytes());
            r03[4..8].copy_from_slice(&x03_key.to_le_bytes());
            r03[8..12].copy_from_slice(&x06_key.to_le_bytes());
            r03[12..16].copy_from_slice(&x06_key.to_le_bytes());
            r03[16] = 0x68; // inline string value type
            r03[18..20].copy_from_slice(&(slen as u16).to_le_bytes());
            r03[24..24 + val_bytes.len()].copy_from_slice(val_bytes);
            records.extend_from_slice(&r03);
        }

        // x07 Component Instance (48 bytes)
        let mut r07 = [0u8; 48];
        r07[0] = 0x07;
        r07[4..8].copy_from_slice(&x07_key.to_le_bytes());
        r07[12..16].copy_from_slice(&x06_key.to_le_bytes());
        r07[24..28].copy_from_slice(&x2d_key.to_le_bytes());
        r07[28..32].copy_from_slice(&ref_sid.to_le_bytes());
        records.extend_from_slice(&r07);

        // x2B Footprint Definition (76 bytes) with local package bounding box
        let half_w = mm_to_units(comp.body_w_mm * 0.5);
        let half_h = mm_to_units(comp.body_h_mm * 0.5);
        let mut r2b = [0u8; 76];
        r2b[0] = 0x2B;
        r2b[2] = 0x01;
        r2b[4..8].copy_from_slice(&x2b_key.to_le_bytes());
        r2b[8..12].copy_from_slice(&fp_sid.to_le_bytes());
        r2b[16..20].copy_from_slice(&(-half_w).to_le_bytes());
        r2b[20..24].copy_from_slice(&(-half_h).to_le_bytes());
        r2b[24..28].copy_from_slice(&half_w.to_le_bytes());
        r2b[28..32].copy_from_slice(&half_h.to_le_bytes());
        r2b[36..40].copy_from_slice(&x2d_key.to_le_bytes());
        records.extend_from_slice(&r2b);

        // x2D Placed Footprint (72 bytes)
        let side_flag: u16 = match comp.side {
            BoardSide::Top => 0,
            BoardSide::Bottom => 1,
        };
        let rot_mdeg = (comp.rotation_deg * 1000.0).round() as i32;
        let cx_u = mm_to_units(comp.x_mm);
        let cy_u = mm_to_units(comp.y_mm);
        let mut r2d = [0u8; 72];
        r2d[0] = 0x2D;
        r2d[2..4].copy_from_slice(&side_flag.to_le_bytes());
        r2d[4..8].copy_from_slice(&x2d_key.to_le_bytes());
        r2d[8..12].copy_from_slice(&x2b_key.to_le_bytes());
        r2d[12..16].copy_from_slice(&x2b_key.to_le_bytes());
        r2d[24..28].copy_from_slice(&0x0001_0000u32.to_le_bytes());
        r2d[28..32].copy_from_slice(&rot_mdeg.to_le_bytes());
        r2d[32..36].copy_from_slice(&cx_u.to_le_bytes());
        r2d[36..40].copy_from_slice(&cy_u.to_le_bytes());
        r2d[40..44].copy_from_slice(&x07_key.to_le_bytes());
        records.extend_from_slice(&r2d);

        // Emit x0D Pin Definitions + x32 Placed Pads
        let rad = comp.rotation_deg.to_radians();
        let cos_a = rad.cos();
        let sin_a = rad.sin();
        let x_sign = if comp.side == BoardSide::Bottom {
            -1.0
        } else {
            1.0
        };

        for pin in &comp.pins {
            let ps_key = emit_padstack(
                pin.shape,
                pin.width_mm,
                pin.height_mm,
                pin.drill_mm,
                &mut keys,
                &mut strs,
                &mut records,
            );
            let x0d_key = keys.alloc(44);
            let x32_key = keys.alloc(84);
            let pin_sid = strs.intern(&pin.pin_number);

            // x0D Pin Definition (44 bytes)
            let mut r0d = [0u8; 44];
            r0d[0] = 0x0D;
            r0d[4..8].copy_from_slice(&x0d_key.to_le_bytes());
            r0d[8..12].copy_from_slice(&pin_sid.to_le_bytes());
            r0d[16..20].copy_from_slice(&mm_to_units(pin.local_x_mm).to_le_bytes());
            r0d[20..24].copy_from_slice(&mm_to_units(pin.local_y_mm).to_le_bytes());
            r0d[24..28].copy_from_slice(&ps_key.to_le_bytes());
            records.extend_from_slice(&r0d);

            // Transform local pin position & size into world-space pad bbox
            let mx = pin.local_x_mm * x_sign;
            let wx = comp.x_mm + mx * cos_a - pin.local_y_mm * sin_a;
            let wy = comp.y_mm + mx * sin_a + pin.local_y_mm * cos_a;
            let half_pw = (pin.width_mm * cos_a.abs() + pin.height_mm * sin_a.abs()) * 0.5;
            let half_ph = (pin.width_mm * sin_a.abs() + pin.height_mm * cos_a.abs()) * 0.5;

            let x04_key = pin
                .net_name
                .as_deref()
                .and_then(|n| net_name_to_x04.get(n).copied())
                .unwrap_or(0);

            // x32 Placed Pad (84 bytes)
            let mut r32 = [0u8; 84];
            r32[0] = 0x32;
            r32[2] = 0x0C;
            r32[4..8].copy_from_slice(&x32_key.to_le_bytes());
            r32[12..16].copy_from_slice(&x04_key.to_le_bytes());
            r32[28..32].copy_from_slice(&x2d_key.to_le_bytes());
            r32[36..40].copy_from_slice(&x0d_key.to_le_bytes());
            r32[56..60].copy_from_slice(&x07_key.to_le_bytes());
            r32[68..72].copy_from_slice(&mm_to_units(wx - half_pw).to_le_bytes());
            r32[72..76].copy_from_slice(&mm_to_units(wy - half_ph).to_le_bytes());
            r32[76..80].copy_from_slice(&mm_to_units(wx + half_pw).to_le_bytes());
            r32[80..84].copy_from_slice(&mm_to_units(wy + half_ph).to_le_bytes());
            records.extend_from_slice(&r32);
        }
    }

    // ------------------------------------------------------------------
    // 6. Emit Inter-Layer Vias (`x33`)
    // ------------------------------------------------------------------
    for via in &spec.vias {
        let ps_key = emit_padstack(
            PadShape::Circle,
            via.outer_mm,
            via.outer_mm,
            via.drill_mm,
            &mut keys,
            &mut strs,
            &mut records,
        );
        let x33_key = keys.alloc(80);
        let x04_key = net_name_to_x04.get(&via.net_name).copied().unwrap_or(0);
        let cx = mm_to_units(via.x_mm);
        let cy = mm_to_units(via.y_mm);
        let r = mm_to_units(via.outer_mm * 0.5);

        let mut r33 = [0u8; 80];
        r33[0] = 0x33;
        r33[2] = 0x12;
        r33[3] = 0x14;
        r33[4..8].copy_from_slice(&x33_key.to_le_bytes());
        r33[12..16].copy_from_slice(&x04_key.to_le_bytes());
        r33[32..36].copy_from_slice(&cx.to_le_bytes());
        r33[36..40].copy_from_slice(&cy.to_le_bytes());
        r33[44..48].copy_from_slice(&ps_key.to_le_bytes());
        r33[64..68].copy_from_slice(&(cx - r).to_le_bytes());
        r33[68..72].copy_from_slice(&(cy - r).to_le_bytes());
        r33[72..76].copy_from_slice(&(cx + r).to_le_bytes());
        r33[76..80].copy_from_slice(&(cy + r).to_le_bytes());
        records.extend_from_slice(&r33);
    }

    // ------------------------------------------------------------------
    // 7. Helper to emit a linked chain of x15 line segments
    // ------------------------------------------------------------------
    let emit_line_chain = |pts: &[(f64, f64)],
                           closed: bool,
                           width_mm: f64,
                           owner_key: u32,
                           keys: &mut KeyAlloc,
                           records: &mut Vec<u8>|
     -> u32 {
        let mut pairs: Vec<((f64, f64), (f64, f64))> = Vec::new();
        for w in pts.windows(2) {
            pairs.push((w[0], w[1]));
        }
        if closed && pts.len() >= 3 {
            pairs.push((*pts.last().unwrap(), pts[0]));
        }
        if pairs.is_empty() {
            return 0;
        }
        let seg_keys: Vec<u32> = (0..pairs.len()).map(|_| keys.alloc(44)).collect();
        let w_u = mm_to_units(width_mm).max(1);
        for (i, ((x1, y1), (x2, y2))) in pairs.iter().enumerate() {
            let next_k = seg_keys.get(i + 1).copied().unwrap_or(owner_key);
            let mut r15 = [0u8; 44];
            r15[0] = 0x15;
            r15[4..8].copy_from_slice(&seg_keys[i].to_le_bytes());
            r15[8..12].copy_from_slice(&next_k.to_le_bytes());
            r15[12..16].copy_from_slice(&owner_key.to_le_bytes());
            r15[24..28].copy_from_slice(&w_u.to_le_bytes());
            r15[28..32].copy_from_slice(&mm_to_units(*x1).to_le_bytes());
            r15[32..36].copy_from_slice(&mm_to_units(*y1).to_le_bytes());
            r15[36..40].copy_from_slice(&mm_to_units(*x2).to_le_bytes());
            r15[40..44].copy_from_slice(&mm_to_units(*y2).to_le_bytes());
            records.extend_from_slice(&r15);
        }
        seg_keys[0]
    };

    // ------------------------------------------------------------------
    // 8. Emit Mechanical Board Outline (`x28` class=0x01, subclass=0xEA)
    // ------------------------------------------------------------------
    if spec.outline_polygon_mm.len() >= 3 {
        let x28_key = keys.alloc(76);
        let head = emit_line_chain(
            &spec.outline_polygon_mm,
            true,
            0.25,
            x28_key,
            &mut keys,
            &mut records,
        );
        let (mut min_x, mut min_y, mut max_x, mut max_y) =
            (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for &(x, y) in &spec.outline_polygon_mm {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let mut r28 = [0u8; 76];
        r28[0] = 0x28;
        r28[2] = 0x01; // Board Geometry
        r28[3] = 0xEA; // Design Outline
        r28[4..8].copy_from_slice(&x28_key.to_le_bytes());
        r28[40..44].copy_from_slice(&head.to_le_bytes());
        r28[60..64].copy_from_slice(&mm_to_units(min_x).to_le_bytes());
        r28[64..68].copy_from_slice(&mm_to_units(min_y).to_le_bytes());
        r28[68..72].copy_from_slice(&mm_to_units(max_x).to_le_bytes());
        r28[72..76].copy_from_slice(&mm_to_units(max_y).to_le_bytes());
        records.extend_from_slice(&r28);
    }

    // ------------------------------------------------------------------
    // 9. Emit Copper Pours (`x28` class=0x06, subclass=layer_index)
    // ------------------------------------------------------------------
    for pour in &spec.pours {
        if pour.polygon_mm.len() < 3 {
            continue;
        }
        let x28_key = keys.alloc(76);
        let x04_key = net_name_to_x04.get(&pour.net_name).copied().unwrap_or(0);
        let head = emit_line_chain(
            &pour.polygon_mm,
            true,
            0.2,
            x28_key,
            &mut keys,
            &mut records,
        );
        let mut r28 = [0u8; 76];
        r28[0] = 0x28;
        r28[2] = 0x06; // Etch Copper
        r28[3] = pour.layer_index as u8;
        r28[4..8].copy_from_slice(&x28_key.to_le_bytes());
        r28[12..16].copy_from_slice(&x04_key.to_le_bytes());
        r28[40..44].copy_from_slice(&head.to_le_bytes());
        records.extend_from_slice(&r28);
    }

    // ------------------------------------------------------------------
    // 10. Emit Routed Copper Tracks (`x05` class=0x06, subclass=layer_index)
    // ------------------------------------------------------------------
    for track in &spec.tracks {
        if track.points_mm.len() < 2 {
            continue;
        }
        let x05_key = keys.alloc(68);
        let x04_key = net_name_to_x04.get(&track.net_name).copied().unwrap_or(0);
        let head = emit_line_chain(
            &track.points_mm,
            false,
            track.width_mm,
            x05_key,
            &mut keys,
            &mut records,
        );
        let mut r05 = [0u8; 68];
        r05[0] = 0x05;
        r05[2] = 0x06;
        r05[3] = track.layer_index as u8;
        r05[4..8].copy_from_slice(&x05_key.to_le_bytes());
        r05[12..16].copy_from_slice(&x04_key.to_le_bytes());
        r05[56..60].copy_from_slice(&head.to_le_bytes());
        records.extend_from_slice(&r05);
    }

    // ------------------------------------------------------------------
    // 11. Emit Silkscreen Text (`x31` body + `x30` anchor)
    // ------------------------------------------------------------------
    for txt in &spec.texts {
        if txt.text.is_empty() {
            continue;
        }
        let tb = txt.text.as_bytes();
        let slen = tb.len() + 1;
        let padded = (slen + 3) & !3;
        let x31_sz = 24 + padded;
        let x31_key = keys.alloc(x31_sz);
        let x30_key = keys.alloc(56);

        let x_u = mm_to_units(txt.x_mm);
        let y_u = mm_to_units(txt.y_mm);

        let mut r31 = vec![0u8; x31_sz];
        r31[0] = 0x31;
        r31[2..4].copy_from_slice(&(slen as u16).to_le_bytes());
        r31[4..8].copy_from_slice(&x31_key.to_le_bytes());
        r31[8..12].copy_from_slice(&x30_key.to_le_bytes());
        r31[12..16].copy_from_slice(&x_u.to_le_bytes());
        r31[16..20].copy_from_slice(&y_u.to_le_bytes());
        r31[22..24].copy_from_slice(&(slen as u16).to_le_bytes());
        r31[24..24 + tb.len()].copy_from_slice(tb);
        records.extend_from_slice(&r31);

        let mut r30 = [0u8; 56];
        r30[0] = 0x30;
        r30[2] = 0x07; // Board Geometry / Silkscreen text
        r30[3] = match txt.side {
            BoardSide::Top => 0xF9,
            BoardSide::Bottom => 0xFA,
        };
        r30[4..8].copy_from_slice(&x30_key.to_le_bytes());
        r30[28..32].copy_from_slice(&x31_key.to_le_bytes());
        r30[40..44].copy_from_slice(&x_u.to_le_bytes());
        r30[44..48].copy_from_slice(&y_u.to_le_bytes());
        records.extend_from_slice(&r30);
    }

    // Emit one sample arc helper check? Unused unless arc primitives are added; keep compiler happy.
    let _ = push_swapped_f64;

    // ------------------------------------------------------------------
    // 12. Append x27 Terminator Block & Assemble Final File Header (0x1200 bytes)
    // ------------------------------------------------------------------
    let str_bytes = strs.encode();
    let x27_block = [0x27u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let total_size = 0x1200 + str_bytes.len() + records.len() + x27_block.len();

    let mut header = vec![0u8; 0x1200];
    // Magic: V17.2 (0x00140400)
    header[0x0000..0x0004].copy_from_slice(&0x0014_0400u32.to_le_bytes());
    // File size at 0x0020
    header[0x0020..0x0024].copy_from_slice(&(total_size as u32).to_le_bytes());
    // x27_end_offset at 0x018C
    header[0x018C..0x0190].copy_from_slice(&(total_size as u32).to_le_bytes());
    // strings_count at 0x0194 and strings_size at 0x0198
    header[0x0194..0x0198].copy_from_slice(&(strs.entries.len() as u32).to_le_bytes());
    header[0x0198..0x019C].copy_from_slice(&(str_bytes.len() as u32).to_le_bytes());
    // Unit accuracy divisor (100 = 0.01 mil) at 0x11CE, unit mode (4 = mils) at 0x11D0
    header[0x11CE..0x11D0].copy_from_slice(&100u16.to_le_bytes());
    header[0x11D0..0x11D4].copy_from_slice(&4u32.to_le_bytes());

    let mut out = Vec::with_capacity(total_size);
    out.extend_from_slice(&header);
    out.extend_from_slice(&str_bytes);
    out.extend_from_slice(&records);
    out.extend_from_slice(&x27_block);
    out
}
