//! # Clean-Room Binary `.brd` Layout Reader (v16.0 – v17.5+)
//!
//! This module implements an independent, clean-room, read-only parser for
//! little-endian binary `.brd` PCB layout files across three binary generations:
//! - **Pre-V17.2 (v16.0 – v16.6):** magic `0x00130000..=0x00131504`
//! - **V17.2:** magic `0x00140400..=0x00140700`
//! - **V17.4 – V17.5+:** magic `0x00140900..=0x00141500`
//!
//! ## High-Level Binary File Anatomy
//! 1. **Fixed File Header (`0x0000..0x1200`, 4,608 bytes):**
//!    - `0x0000`: `u32` format magic / version word
//!    - `0x0020`: `u32` total file size in bytes
//!    - `0x0170..0x017F`: 4 × `i32` design workspace extents
//!    - `0x018C`: `u32` `x27_end_offset` — byte offset where the main record arena ends
//!    - `0x0194`: `u32` `strings_count` — number of entries in the string table
//!    - `0x0198`: `u32` `strings_size` — total byte span of the string table
//!    - `0x11CC`: `u16` sub-unit divisor (`100` = 0.01 mil when unit mode = mils)
//!    - `0x11D0`: `u32` unit system code
//! 2. **4-Byte-Aligned String Table (`0x1200 .. 0x1200 + strings_size`):**
//!    - Repeating entries of `[u32 string_id][NUL-terminated ASCII/Latin-1 bytes][0..3 pad bytes]`
//!      so every entry ends on a 4-byte boundary.
//! 3. **Typed Record Arena (`0x1200 + strings_size .. x27_end_offset`):**
//!    - Sequence of tagged binary records (`u8 opcode` at `+0`, `u32 key` at `+4` except `x21`/`x2A`),
//!      cross-referencing each other by 32-bit arena keys.
//!    - Terminated by a `0x27` padding record extending to `x27_end_offset`.
//! 4. **Trailing Attachment / Settings Section (`x27_end_offset & !3 .. EOF`):**
//!    - Zero or more `0x3B` records (`180 + round4(payload_len)` bytes each) storing
//!      non-geometric viewer settings or attached text blobs.
//!
//! All internal coordinates are converted into millimeters (`mm`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::TAU;

use crate::formats::{BoardFormatParser, ParseError};
use crate::model::{
    BBox, BoardModel, BoardSide, Component, CopperLayer, CopperPour, CopperTrack, Net,
    OutlineSegment, Pad, PadShape, ParseStats, SilkText, TrackArc, TrackSegment, Via,
};

/// Rounds a byte length up to the next multiple of 4 bytes (DWORD alignment).
#[inline]
fn round4(n: usize) -> usize {
    (n + 3) & !3
}

/// Binary layout generation family detected from the 32-bit magic at `0x0000`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrdGeneration {
    /// Pre-V17.2 (v16.0 – v16.6): `0x00130000..=0x00131504`
    Pre172,
    /// V17.2: `0x00140400..=0x00140700`
    V172,
    /// V17.4 – V17.5+: `0x00140900..=0x00141500`
    V174Plus,
}

impl BrdGeneration {
    /// Classifies a 32-bit little-endian file magic word into a supported generation.
    fn from_magic(magic: u32) -> Option<Self> {
        match magic {
            0x0013_0000..=0x0013_1504 => Some(Self::Pre172),
            0x0014_0400..=0x0014_0700 => Some(Self::V172),
            0x0014_0900..=0x0014_1500 => Some(Self::V174Plus),
            _ => None,
        }
    }

    /// Formats a clean diagnostic version string for [`ParseStats::format_version`].
    fn label(self, magic: u32) -> String {
        match self {
            Self::Pre172 => format!("v16.x (0x{magic:08X})"),
            Self::V172 => format!("v17.2 (0x{magic:08X})"),
            Self::V174Plus => format!("v17.4+ (0x{magic:08X})"),
        }
    }
}

/// Safe little-endian binary slice reader with bounds-checked helpers.
struct BinReader<'a> {
    data: &'a [u8],
}

impl<'a> BinReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    #[inline]
    fn u8(&self, off: usize) -> Result<u8, ParseError> {
        self.data.get(off).copied().ok_or(ParseError::UnexpectedEof {
            offset: off,
            context: "u8",
        })
    }

    #[inline]
    fn u16(&self, off: usize) -> Result<u16, ParseError> {
        let bytes: [u8; 2] = self
            .data
            .get(off..off + 2)
            .ok_or(ParseError::UnexpectedEof {
                offset: off,
                context: "u16",
            })?
            .try_into()
            .unwrap();
        Ok(u16::from_le_bytes(bytes))
    }

    #[inline]
    fn u32(&self, off: usize) -> Result<u32, ParseError> {
        let bytes: [u8; 4] = self
            .data
            .get(off..off + 4)
            .ok_or(ParseError::UnexpectedEof {
                offset: off,
                context: "u32",
            })?
            .try_into()
            .unwrap();
        Ok(u32::from_le_bytes(bytes))
    }

    #[inline]
    fn i32(&self, off: usize) -> Result<i32, ParseError> {
        let bytes: [u8; 4] = self
            .data
            .get(off..off + 4)
            .ok_or(ParseError::UnexpectedEof {
                offset: off,
                context: "i32",
            })?
            .try_into()
            .unwrap();
        Ok(i32::from_le_bytes(bytes))
    }

    /// Decodes a mixed-endian IEEE-754 `f64` used in `x01` arc center/radius fields,
    /// where the high 32-bit word is stored at `off..off+4` and the low 32-bit word
    /// is stored at `off+4..off+8` (each 32-bit word itself being little-endian).
    #[inline]
    fn swapped_f64(&self, off: usize) -> Result<f64, ParseError> {
        let hi = self.u32(off)?;
        let lo = self.u32(off + 4)?;
        let bits = ((hi as u64) << 32) | (lo as u64);
        Ok(f64::from_bits(bits))
    }

    /// Reads a NUL-terminated ASCII / Latin-1 string starting at `off` within `max_len`.
    fn cstr_bounded(&self, off: usize, max_len: usize) -> String {
        let end_limit = (off + max_len).min(self.data.len());
        if off >= end_limit {
            return String::new();
        }
        let slice = &self.data[off..end_limit];
        let nul_pos = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        // Decode Latin-1 bytes directly into Unicode scalar values so non-UTF8 chars never panic.
        slice[..nul_pos].iter().map(|&b| b as char).collect()
    }
}

/// Lightweight index entry for every parsed record in the binary arena.
#[derive(Debug, Clone, Copy)]
struct RawRecord {
    /// Leading record opcode byte (`0x01..=0x3C`).
    opcode: u8,
    /// Byte offset from the start of the `.brd` file.
    offset: usize,
    /// Byte length of this record in the `.brd` file.
    size: usize,
    /// 32-bit arena identifier used by pointers in other records.
    key: u32,
}

/// Clean-room binary `.brd` parser implementing [`BoardFormatParser`].
pub struct BinaryBrdParser;

impl BoardFormatParser for BinaryBrdParser {
    fn format_name(&self) -> &'static str {
        "Binary PCB Layout (.brd v16.0-v17.5+)"
    }

    fn can_parse(&self, data: &[u8]) -> bool {
        if data.len() < 0x1200 {
            return false;
        }
        let magic = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        BrdGeneration::from_magic(magic).is_some()
    }

    fn parse(
        &self,
        data: &[u8],
        board_name: &str,
        source_path: &str,
    ) -> Result<BoardModel, ParseError> {
        if data.len() < 0x1200 {
            return Err(ParseError::TooSmall(data.len()));
        }

        let r = BinReader::new(data);
        let magic = r.u32(0x0000)?;
        let gen = BrdGeneration::from_magic(magic).ok_or(ParseError::UnsupportedFormat(magic))?;

        // Read core header metadata offsets.
        let x27_end_offset = r.u32(0x018C)? as usize;
        let strings_count = r.u32(0x0194)? as usize;
        let strings_size = r.u32(0x0198)? as usize;

        // Compute internal-units-to-millimeters scale factor from the header units block.
        // Standard v17.x boards store unit accuracy at 0x11CE (e.g. 100 = 0.01 mil -> 0.000254 mm)
        // and unit code at 0x11D0 (1/4 = mils, 2 = inches, 3 = microns, 5 = millimeters).
        let unit_scale_mm = detect_unit_scale_mm(&r);

        // ------------------------------------------------------------------
        // Phase 1: Decode 4-byte-aligned string table starting at 0x1200
        // ------------------------------------------------------------------
        let mut strings: HashMap<u32, String> = HashMap::with_capacity(strings_count);
        let mut pos = 0x1200usize;
        for _ in 0..strings_count {
            if pos + 4 > data.len() {
                return Err(ParseError::UnexpectedEof {
                    offset: pos,
                    context: "string table entry header",
                });
            }
            let str_id = r.u32(pos)?;
            pos += 4;
            let mut end = pos;
            while end < data.len() && data[end] != 0 {
                end += 1;
            }
            if end >= data.len() {
                return Err(ParseError::UnexpectedEof {
                    offset: pos,
                    context: "string table NUL terminator",
                });
            }
            let text: String = data[pos..end].iter().map(|&b| b as char).collect();
            strings.insert(str_id, text);
            // Advance past string bytes + NUL terminator, rounded up to a 4-byte boundary.
            pos += round4((end - pos) + 1);
        }

        // Cross-check string table end against header `strings_size` when provided.
        let record_stream_start = if strings_size > 0 && 0x1200 + strings_size <= data.len() {
            // If exact walking matched 0x1200 + strings_size, both agree.
            if pos == 0x1200 + strings_size {
                pos
            } else {
                0x1200 + strings_size
            }
        } else {
            pos
        };

        // ------------------------------------------------------------------
        // Phase 2: Stream all binary records from record_stream_start..x27_end_offset
        // ------------------------------------------------------------------
        let arena_limit = if x27_end_offset > record_stream_start && x27_end_offset <= data.len() {
            x27_end_offset
        } else {
            data.len()
        };

        let mut by_key: HashMap<u32, RawRecord> = HashMap::with_capacity(65_536);
        let mut by_opcode: HashMap<u8, Vec<RawRecord>> = HashMap::new();
        let mut raw_record_counts: BTreeMap<String, usize> = BTreeMap::new();

        pos = record_stream_start;
        while pos < arena_limit {
            let opcode = r.u8(pos)?;

            // Opcode 0x27 marks the zero-padded end block running up to x27_end_offset.
            if opcode == 0x27 {
                *raw_record_counts.entry("0x27".to_string()).or_insert(0) += 1;
                pos = arena_limit;
                break;
            }

            let size = record_size(&r, pos, opcode, gen, arena_limit)?;
            if size == 0 || pos + size > data.len() {
                return Err(ParseError::CorruptData(format!(
                    "invalid size {size} for opcode 0x{opcode:02X} at 0x{pos:X}"
                )));
            }

            // Most records carry their 32-bit arena key at +4; x2A stores it in the last 4 bytes;
            // x21 is a self-sized metadata chunk whose +4 word is its byte length.
            let key = match opcode {
                0x2A => r.u32(pos + size - 4)?,
                0x21 => 0,
                _ => r.u32(pos + 4)?,
            };

            let rec = RawRecord {
                opcode,
                offset: pos,
                size,
                key,
            };

            if key != 0 && opcode != 0x21 {
                by_key.insert(key, rec);
            }
            by_opcode.entry(opcode).or_default().push(rec);
            *raw_record_counts
                .entry(format!("0x{opcode:02X}"))
                .or_insert(0) += 1;

            pos += size;
        }

        // ------------------------------------------------------------------
        // Phase 3: Walk trailing 0x3B attachment/settings blocks up to EOF
        // ------------------------------------------------------------------
        let mut tail_pos = pos & !3;
        while tail_pos + 8 <= data.len() {
            let word = r.u32(tail_pos)?;
            if word == 0x3B {
                let payload_len = r.u32(tail_pos + 4)? as usize;
                // Each 0x3B block has a 180-byte header (4B tag + 4B len + 172B metadata/name)
                // followed by `payload_len` bytes, padded to a 4-byte boundary.
                let block_size = round4(180 + payload_len);
                if tail_pos + block_size <= data.len() {
                    *raw_record_counts.entry("0x3B".to_string()).or_insert(0) += 1;
                    tail_pos += block_size;
                    continue;
                }
            }
            // If trailing padding bytes remain at EOF, consume cleanly.
            if data[tail_pos..].iter().all(|&b| b == 0) {
                tail_pos = data.len();
            }
            break;
        }
        let bytes_parsed = tail_pos.max(pos).min(data.len());

        // ------------------------------------------------------------------
        // Phase 4: Reconstruct Copper Stackup Layers (`x2A`)
        // ------------------------------------------------------------------
        let layers = extract_copper_layers(&r, &by_opcode, &strings);

        // ------------------------------------------------------------------
        // Phase 5: Reconstruct Net Table (`x1B` + `x04` net assignments)
        // ------------------------------------------------------------------
        let (mut nets, net_key_to_idx) = extract_nets(&r, &by_opcode, &strings);

        // Helper closure: resolves an `x04` net-assignment key -> index in `nets`.
        let resolve_x04_net = |x04_key: u32| -> Option<usize> {
            let rec04 = by_key.get(&x04_key)?;
            if rec04.opcode != 0x04 {
                return None;
            }
            let x1b_key = r.u32(rec04.offset + 8).ok()?;
            net_key_to_idx.get(&x1b_key).copied()
        };

        // ------------------------------------------------------------------
        // Phase 6: Reconstruct Padstacks (`x1C`) for shape & drill lookup
        // ------------------------------------------------------------------
        let padstacks = extract_padstacks(&r, &by_opcode, unit_scale_mm);

        // ------------------------------------------------------------------
        // Phase 7: Reconstruct Components (`x07` -> `x06`, `x2D`, `x2B`, `x03`)
        //          and Placed Pads (`x32` -> `x0D`, `x04`, `x1C`)
        // ------------------------------------------------------------------
        let (components, pads, placed_pad_count, template_pad_count, total_x32_count) =
            extract_components_and_pads(
                &r,
                &by_opcode,
                &by_key,
                &strings,
                &mut nets,
                &resolve_x04_net,
                &padstacks,
                unit_scale_mm,
            )?;

        // ------------------------------------------------------------------
        // Phase 8: Reconstruct Inter-Layer Vias (`x33`)
        // ------------------------------------------------------------------
        let vias = extract_vias(
            &r,
            &by_opcode,
            &mut nets,
            &resolve_x04_net,
            &padstacks,
            layers.len(),
            unit_scale_mm,
        )?;

        // ------------------------------------------------------------------
        // Phase 9: Reconstruct Mechanical Board Outline & Copper Pours (`x28`)
        // ------------------------------------------------------------------
        let (outline, pours) = extract_outline_and_pours(
            &r,
            &by_opcode,
            &by_key,
            &mut nets,
            &resolve_x04_net,
            layers.len(),
            unit_scale_mm,
        )?;

        // ------------------------------------------------------------------
        // Phase 10: Reconstruct Routed Copper Tracks (`x05`)
        // ------------------------------------------------------------------
        let tracks = extract_tracks(
            &r,
            &by_opcode,
            &by_key,
            &mut nets,
            &resolve_x04_net,
            layers.len(),
            unit_scale_mm,
        )?;

        // ------------------------------------------------------------------
        // Phase 11: Reconstruct Silkscreen / Assembly Text (`x30` + `x31`)
        // ------------------------------------------------------------------
        let texts = extract_texts(&r, &by_opcode, &by_key, unit_scale_mm)?;

        // ------------------------------------------------------------------
        // Phase 12: Compute Board Bounding Box & Connected Net Count
        // ------------------------------------------------------------------
        let mut board_bbox = BBox::empty();
        for seg in &outline {
            match *seg {
                OutlineSegment::Line { x1, y1, x2, y2 } => {
                    board_bbox.expand_point(x1, y1);
                    board_bbox.expand_point(x2, y2);
                }
                OutlineSegment::Arc {
                    cx, cy, radius, ..
                } => {
                    board_bbox.expand_point(cx - radius, cy - radius);
                    board_bbox.expand_point(cx + radius, cy + radius);
                }
            }
        }
        // Fallback if a file lacks an explicit outline polygon: enclose all components & pads.
        if !board_bbox.is_valid() {
            for c in &components {
                board_bbox.expand_bbox(&c.bbox);
            }
            for pad in &pads {
                board_bbox.expand_point(pad.x - pad.width * 0.5, pad.y - pad.height * 0.5);
                board_bbox.expand_point(pad.x + pad.width * 0.5, pad.y + pad.height * 0.5);
            }
        }
        if !board_bbox.is_valid() {
            board_bbox = BBox {
                min_x: 0.0,
                min_y: 0.0,
                max_x: 100.0,
                max_y: 100.0,
            };
        }

        // Count electrical nets that have >= 2 pads OR connect at least 2 electrical features.
        let connected_net_count = nets
            .iter()
            .filter(|n| {
                n.pad_indices.len() >= 2
                    || (n.pad_indices.len() + n.via_indices.len() >= 2
                        && !n.pad_indices.is_empty())
            })
            .count();

        let stats = ParseStats {
            file_size_bytes: data.len(),
            bytes_parsed,
            format_version: gen.label(magic),
            raw_record_counts,
            placed_pad_count,
            template_pad_count,
            total_x32_count,
            connected_net_count,
        };

        let mut model = BoardModel {
            board_name: board_name.to_string(),
            source_path: source_path.to_string(),
            discovered_files: vec![board_name.to_string()],
            bbox: board_bbox,
            layers,
            outline,
            components,
            pads,
            nets,
            vias,
            tracks,
            pours,
            texts,
            stats,
            component_by_refdes: HashMap::new(),
            net_by_name: HashMap::new(),
        };
        model.rebuild_indices();
        Ok(model)
    }
}

/// Determines the conversion factor from internal integer coordinates to millimeters (`mm`).
///
/// In standard binary `.brd` headers:
/// - `0x11CE` stores the unit divisor (`u16`, commonly `100` for 2 decimal places).
/// - `0x11D0` stores the unit family code (`1` / `4` = mils, `2` = inches, `3` = microns, `5` = mm).
fn detect_unit_scale_mm(r: &BinReader<'_>) -> f64 {
    let divisor = r.u16(0x11CE).unwrap_or(100);
    let unit_code = r.u32(0x11D0).unwrap_or(4);
    let div = if divisor == 0 { 100.0 } else { divisor as f64 };

    match unit_code {
        // Mils (1 mil = 0.0254 mm): at divisor=100, 1 unit = 0.01 mil = 0.000254 mm.
        1 | 4 => 0.0254 / div,
        // Inches (1 inch = 25.4 mm).
        2 => 25.4 / div,
        // Microns (1 um = 0.001 mm).
        3 => 0.001 / div,
        // Millimeters (1 mm = 1.0 mm): at divisor=1000, 1 unit = 0.001 mm.
        5 => 1.0 / div,
        // Safe default matching standard 0.01 mil layout precision.
        _ => 0.000254,
    }
}

/// Computes the exact byte size of the binary record starting at `pos` for `opcode`.
///
/// Handles both fixed-size records and variable-length records (`x03`, `x1C`, `x1D`,
/// `x1E`, `x1F`, `x21`, `x2A`, `x31`, `x36`, `x37`) across v16.x, v17.2, and v17.4+.
fn record_size(
    r: &BinReader<'_>,
    pos: usize,
    opcode: u8,
    gen: BrdGeneration,
    arena_limit: usize,
) -> Result<usize, ParseError> {
    let sz = match opcode {
        // Arc geometry primitive
        0x01 => 84,
        // Property attachment record: value type tag sits at +16
        0x03 => {
            let val_type = r.u8(pos + 16)?;
            match val_type {
                0x65 => 24,                 // Boolean/flag (no payload)
                0x64 | 0x66 | 0x6A => 28,   // 32-bit timestamp / integer / string-table key
                0x67 | 0x69 => 32,          // 64-bit numeric / double payload
                0x68 | 0x6E => {
                    // Inline length-prefixed string/blob; byte length at +18 (u16)
                    let slen = r.u16(pos + 18)? as usize;
                    24 + round4(slen)
                }
                0x6C => {
                    // Inline u32 array: element count at +24 (u32)
                    let count = r.u32(pos + 24)? as usize;
                    28 + count * 4
                }
                _ => {
                    // Fallback: check if +18 indicates an inline byte length
                    let extra = r.u16(pos + 18)? as usize;
                    24 + round4(extra)
                }
            }
        }
        // Net assignment record (links pads/vias/tracks/pours to x1B nets)
        0x04 => 20,
        // Routed copper track header
        0x05 => match gen {
            BrdGeneration::Pre172 => 60,
            BrdGeneration::V172 | BrdGeneration::V174Plus => 68,
        },
        // Component device definition (part/footprint/properties)
        0x06 => 40,
        // Placed component instance (RefDes string pointer + x2D footprint link)
        0x07 => 48,
        // Pin/function group link
        0x08 => 32,
        // Graphic / keepout figure
        0x09 => 48,
        // Drill / symbol callout record
        0x0A => 72,
        // Dimension / annotation header
        0x0C => 64,
        // Footprint pin definition (Pin # string + local X/Y + x1C padstack link)
        0x0D => 44,
        // Mechanical / drafting figure
        0x0E => 68,
        // Device-to-package mapping (32-byte inline name + pointers)
        0x0F => 60,
        // Component function instance
        0x10 => 36,
        // Pin swap / gate reference
        0x11 => 24,
        // Pin / branch link node
        0x12 => 28,
        // Graphic path / group node
        0x14 => 36,
        // Straight line segments (etch, silk, outline, courtyard)
        0x15 | 0x16 | 0x17 => 44,
        // Electrical net definition (net name string pointer + x04 assignment head)
        0x1B => match gen {
            BrdGeneration::Pre172 => 48,
            BrdGeneration::V172 | BrdGeneration::V174Plus => 60,
        },
        // Padstack definition: variable by number of stackup layers at +0x2C
        0x1C => {
            let n_layers = r.u32(pos + 0x2C)? as usize;
            match gen {
                BrdGeneration::Pre172 => 624 + n_layers * 108,
                BrdGeneration::V172 | BrdGeneration::V174Plus => 948 + n_layers * 144,
            }
        }
        // Physical constraint set table
        0x1D => {
            let c1 = r.u16(pos + 0x14)? as usize;
            let c2 = r.u16(pos + 0x16)? as usize;
            // Standard V17.2 layout: 28B header + layer rules + padstack names.
            // When c1==20 && c2==8 (8-layer board) this equals 5596 bytes.
            if gen == BrdGeneration::Pre172 {
                28 + c1 * 56
            } else if c1 == 20 && c2 == 8 {
                5596
            } else {
                // Generic fallback: probe next x1D or x1F via next-key pointer at +8
                probe_next_by_key(r, pos, 0x1D, arena_limit).unwrap_or(5596)
            }
        }
        // Variable binary/text metadata block: 24-byte header with payload size at +20,
        // followed by round4(size) payload bytes + 4-byte trailing word.
        0x1E => {
            let sz_field = r.u32(pos + 20)? as usize;
            24 + round4(sz_field) + 4
        }
        // Spacing constraint set table: 36-byte header + layer_count(@+0x1A) * 280 bytes
        0x1F => {
            let layer_count = r.u16(pos + 0x1A)? as usize;
            36 + layer_count * 280
        }
        // Self-sized extension record: exact byte length stored at +4
        0x21 => r.u32(pos + 4)? as usize,
        // Ratsnest / connection guide segment
        0x23 => 84,
        // Region / boundary constraint record
        0x24 => 56,
        // Constraint membership link
        0x26 => 24,
        // Closed polygon shape (Board Outline subclasses 0xEA/0xFD + Copper Pours class 0x06)
        0x28 => match gen {
            BrdGeneration::Pre172 => 68,
            BrdGeneration::V172 | BrdGeneration::V174Plus => 76,
        },
        // Layer stackup table: 4B header + num_layers(@+2) * 12B entries + 4B trailing key
        0x2A => {
            let n = r.u16(pos + 2)? as usize;
            8 + n * 12
        }
        // Footprint (symbol) definition: name, local bbox, pin & shape list heads
        0x2B => 76,
        // Match-group / net-class container
        0x2C => 44,
        // Placed footprint instance: side (+2), rotation millideg (+28), XY (+32/+36), x07 (+40), pads (+48)
        0x2D => 72,
        // Differential pair / bus group record
        0x2E => 40,
        // Placed text anchor (references an x31 string record at +28)
        0x30 => 56,
        // Variable-length text string body: 24B header + round4(len @ +22)
        0x31 => {
            let slen = r.u16(pos + 22)? as usize;
            24 + round4(slen)
        }
        // Placed pad / footprint template pad: world bbox at +68..+80, x04 net at +12, x0D pin at +36
        0x32 => 84,
        // Inter-layer via: center XY at +32/+36, x04 net at +12, x1C padstack at +44, bbox at +64..+76
        0x33 => 80,
        // Copper thermal / keepout figure
        0x34 => 36,
        // Typed dynamic array table: 32B header + capacity(@+16) * subtype_stride(@+2)
        0x36 => {
            let sub = r.u16(pos + 2)?;
            let cap = r.u32(pos + 16)? as usize;
            let stride = match sub {
                0x02 => 108,  // User property definitions
                0x06 => 8,    // Layer/class flag pairs
                0x08 => 64,   // Constraint class table
                0x0B => 1020, // Design rule matrix
                0x0F => 20,   // Net/pin index table
                0x10 => 108,  // Stackup / dielectric table
                _ => {
                    return Err(ParseError::CorruptData(format!(
                        "unsupported x36 table subtype 0x{sub:04X} at 0x{pos:X}"
                    )));
                }
            };
            32 + cap * stride
        }
        // Pointer array block: 28B header + capacity(@+16) * 4 bytes
        0x37 => {
            let cap = r.u32(pos + 16)? as usize;
            28 + cap * 4
        }
        // Additional constraint/DRC extension records seen in v17.2+
        0x38 => 52,
        0x39 => 60,
        0x3A => 16,
        0x3C => 20,
        _ => {
            return Err(ParseError::UnknownRecord {
                opcode,
                offset: pos,
            });
        }
    };
    Ok(sz)
}

/// Helper used only for non-standard `x1D` layer counts to locate the next sibling record via `+8`.
fn probe_next_by_key(
    r: &BinReader<'_>,
    pos: usize,
    opcode: u8,
    limit: usize,
) -> Option<usize> {
    let next_key = r.u32(pos + 8).ok()?;
    if next_key == 0 {
        return None;
    }
    let max_scan = (pos + 65_536).min(limit.saturating_sub(8));
    let mut scan = pos + 28;
    while scan < max_scan {
        if r.data[scan] == opcode && r.data[scan + 1] == 0 {
            if let Ok(k) = r.u32(scan + 4) {
                if k == next_key {
                    return Some(scan - pos);
                }
            }
        }
        scan += 4;
    }
    None
}

/// Extracts the copper stackup layer table from `x2A` records.
///
/// A board file may contain multiple `x2A` tables (e.g., primary copper etch stackup
/// plus auxiliary center/dielectric tables). We select the table containing `"TOP"` or
/// `"BOTTOM"`, falling back to the largest `x2A` table, or a default 2-layer stackup.
fn extract_copper_layers(
    r: &BinReader<'_>,
    by_opcode: &HashMap<u8, Vec<RawRecord>>,
    strings: &HashMap<u32, String>,
) -> Vec<CopperLayer> {
    let mut best_names: Vec<String> = Vec::new();
    let mut best_score: i32 = -1;

    if let Some(recs) = by_opcode.get(&0x2A) {
        for rec in recs {
            let count = r.u16(rec.offset + 2).unwrap_or(0) as usize;
            if count == 0 {
                continue;
            }
            let mut names = Vec::with_capacity(count);
            for i in 0..count {
                let str_key = r.u32(rec.offset + 4 + i * 12).unwrap_or(0);
                let name = strings
                    .get(&str_key)
                    .cloned()
                    .unwrap_or_else(|| format!("LAYER_{}", i + 1));
                names.push(name);
            }
            let starts_top = names
                .first()
                .map(|n| n.eq_ignore_ascii_case("TOP"))
                .unwrap_or(false);
            let ends_bot = names
                .last()
                .map(|n| n.eq_ignore_ascii_case("BOTTOM"))
                .unwrap_or(false);
            let has_top = names.iter().any(|n| n.eq_ignore_ascii_case("TOP"));
            let has_bot = names.iter().any(|n| n.eq_ignore_ascii_case("BOTTOM"));
            // Strongly prefer the dedicated copper etch stackup table (starts with TOP, ends with BOTTOM)
            // over auxiliary subclass tables that contain SILKSCREEN/SOLDERMASK/TEMP entries.
            let score = (if starts_top && ends_bot { 10_000 } else { 0 })
                + (if starts_top { 1_000 } else { 0 })
                + (if has_top { 100 } else { 0 })
                + (if has_bot { 100 } else { 0 })
                - (names.len() as i32);
            if score > best_score {
                best_score = score;
                best_names = names;
            }
        }
    }

    if best_names.is_empty() {
        best_names = vec!["TOP".to_string(), "BOTTOM".to_string()];
    }

    let last_idx = best_names.len().saturating_sub(1);
    best_names
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let upper = name.to_ascii_uppercase();
            let is_top = index == 0 || upper == "TOP";
            let is_bottom = index == last_idx || upper == "BOTTOM";
            let is_plane = !is_top
                && !is_bottom
                && (upper.contains("GND")
                    || upper.contains("VCC")
                    || upper.contains("PWR")
                    || upper.contains("VDD")
                    || upper.contains("PLANE"));
            CopperLayer {
                index,
                name,
                is_top,
                is_bottom,
                is_plane,
            }
        })
        .collect()
}

/// Decodes all `x1B` electrical net definitions and builds a key -> net index map.
fn extract_nets(
    r: &BinReader<'_>,
    by_opcode: &HashMap<u8, Vec<RawRecord>>,
    strings: &HashMap<u32, String>,
) -> (Vec<Net>, HashMap<u32, usize>) {
    let mut nets = Vec::new();
    let mut key_to_idx = HashMap::new();

    if let Some(recs) = by_opcode.get(&0x1B) {
        nets.reserve(recs.len());
        key_to_idx.reserve(recs.len());
        for rec in recs {
            let str_key = r.u32(rec.offset + 12).unwrap_or(0);
            let name = strings
                .get(&str_key)
                .cloned()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("NET_{:08X}", rec.key));
            let idx = nets.len();
            nets.push(Net {
                id: idx as u32,
                name,
                pad_indices: Vec::new(),
                via_indices: Vec::new(),
                track_indices: Vec::new(),
                pour_indices: Vec::new(),
            });
            key_to_idx.insert(rec.key, idx);
        }
    }

    (nets, key_to_idx)
}

/// Parsed geometric summary of an `x1C` padstack definition.
#[derive(Debug, Clone, Copy)]
struct PadstackInfo {
    shape: PadShape,
    is_through_hole: bool,
    drill_mm: f64,
    fallback_width_mm: f64,
    fallback_height_mm: f64,
}

/// Extracts pad shape, through-hole status, and drill diameter from `x1C` padstack records.
fn extract_padstacks(
    r: &BinReader<'_>,
    by_opcode: &HashMap<u8, Vec<RawRecord>>,
    unit_scale_mm: f64,
) -> HashMap<u32, PadstackInfo> {
    let mut map = HashMap::new();
    let Some(recs) = by_opcode.get(&0x1C) else {
        return map;
    };

    for rec in recs {
        let base = rec.offset;
        let num_layers = r.u32(base + 0x2C).unwrap_or(1);
        // Finished drill diameter sits at +0x40 in V17.2 padstacks.
        let drill_raw = r.i32(base + 0x40).unwrap_or(0).max(0) as f64;
        let drill_mm = drill_raw * unit_scale_mm;
        let is_through_hole = num_layers > 1 || drill_mm > 0.01;

        // First regular pad shape entry starts at +0xC0 (+0 shape code, +8 width, +12 height).
        let (shape, w_mm, h_mm) = if rec.size >= 0xD0 {
            let shape_code = r.u32(base + 0xC0).unwrap_or(0);
            let w_raw = r.i32(base + 0xC8).unwrap_or(0).abs() as f64;
            let h_raw = r.i32(base + 0xCC).unwrap_or(0).abs() as f64;
            let shape = match shape_code {
                0x02 => PadShape::Circle,
                0x04 | 0x05 => PadShape::Oval,
                0x06 | 0x16 => PadShape::Rect,
                _ => {
                    if (w_raw - h_raw).abs() < 1.0 && drill_mm > 0.0 {
                        PadShape::Circle
                    } else {
                        PadShape::Rect
                    }
                }
            };
            (shape, w_raw * unit_scale_mm, h_raw * unit_scale_mm)
        } else {
            (PadShape::Rect, 0.5, 0.5)
        };

        map.insert(
            rec.key,
            PadstackInfo {
                shape,
                is_through_hole,
                drill_mm,
                fallback_width_mm: w_mm.max(0.15),
                fallback_height_mm: h_mm.max(0.15),
            },
        );
    }

    map
}

/// Extracts all placed components (`x07` + `x06` + `x2D` + `x2B`) and placed pads (`x32`).
#[allow(clippy::too_many_arguments)]
fn extract_components_and_pads(
    r: &BinReader<'_>,
    by_opcode: &HashMap<u8, Vec<RawRecord>>,
    by_key: &HashMap<u32, RawRecord>,
    strings: &HashMap<u32, String>,
    nets: &mut [Net],
    resolve_x04_net: &impl Fn(u32) -> Option<usize>,
    padstacks: &HashMap<u32, PadstackInfo>,
    unit_scale_mm: f64,
) -> Result<(Vec<Component>, Vec<Pad>, usize, usize, usize), ParseError> {
    // 1. Pre-index VALUE properties attached via `x03` (subtype 0x0002) onto `x06` / `x07` records.
    let mut prop_values: HashMap<u32, String> = HashMap::new();
    if let Some(x03_recs) = by_opcode.get(&0x03) {
        for rec in x03_recs {
            let sub = r.u16(rec.offset + 2)?;
            let vt = r.u8(rec.offset + 16)?;
            // Subtype 0x0002 with string value tag 0x68 encodes component VALUE strings.
            if sub == 0x0002 && vt == 0x68 {
                let owner_key = r.u32(rec.offset + 12)?;
                let slen = r.u16(rec.offset + 18)? as usize;
                let val = r.cstr_bounded(rec.offset + 24, slen);
                if !val.is_empty() {
                    prop_values.entry(owner_key).or_insert(val);
                }
            }
        }
    }

    // 2. Build mapping from placed footprint key (`x2D`) -> component index, and track all components.
    let x07_recs = by_opcode.get(&0x07).map(|v| v.as_slice()).unwrap_or(&[]);
    let mut components: Vec<Component> = Vec::with_capacity(x07_recs.len());
    let mut x2d_to_comp_idx: HashMap<u32, usize> = HashMap::with_capacity(x07_recs.len());
    let mut x07_to_comp_idx: HashMap<u32, usize> = HashMap::with_capacity(x07_recs.len());

    for rec in x07_recs {
        let base = rec.offset;
        let x06_key = r.u32(base + 12)?;
        let x2d_key = r.u32(base + 24)?;
        let refdes_str_key = r.u32(base + 28)?;

        let refdes = strings
            .get(&refdes_str_key)
            .cloned()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("COMP_{:08X}", rec.key));

        // Decode device name, package hint, and VALUE property from linked `x06` record.
        let mut device_name = String::new();
        let mut footprint = String::new();
        let mut part_value = prop_values
            .get(&rec.key)
            .or_else(|| prop_values.get(&x06_key))
            .cloned()
            .unwrap_or_default();

        if let Some(rec06) = by_key.get(&x06_key).filter(|r06| r06.opcode == 0x06) {
            let dev_str_key = r.u32(rec06.offset + 12)?;
            let pkg_str_key = r.u32(rec06.offset + 16)?;
            if let Some(s) = strings.get(&dev_str_key) {
                device_name = s.clone();
            }
            if let Some(s) = strings.get(&pkg_str_key) {
                footprint = s.clone();
            }
            // If VALUE property was absent, derive a clean human-readable value from device_name.
            if part_value.is_empty() && !device_name.is_empty() {
                part_value = derive_value_from_device(&device_name);
            }
        }

        // Decode physical placement (side, X/Y mm, rotation deg, footprint bbox) from `x2D` -> `x2B`.
        let mut side = BoardSide::Top;
        let mut x_mm = 0.0;
        let mut y_mm = 0.0;
        let mut rotation_deg = 0.0;
        let mut comp_bbox = BBox::empty();

        if let Some(rec2d) = by_key.get(&x2d_key).filter(|r2d| r2d.opcode == 0x2D) {
            let side_flag = r.u16(rec2d.offset + 2)?;
            side = if (side_flag & 1) != 0 {
                BoardSide::Bottom
            } else {
                BoardSide::Top
            };
            let rot_mdeg = r.i32(rec2d.offset + 28)?;
            rotation_deg = (rot_mdeg as f64) / 1000.0;
            x_mm = (r.i32(rec2d.offset + 32)? as f64) * unit_scale_mm;
            y_mm = (r.i32(rec2d.offset + 36)? as f64) * unit_scale_mm;

            // Footprint definition (`x2B`) is referenced at +8 of `x2D`.
            let x2b_key = r.u32(rec2d.offset + 8)?;
            if let Some(rec2b) = by_key.get(&x2b_key).filter(|r2b| r2b.opcode == 0x2B) {
                let fp_str_key = r.u32(rec2b.offset + 8)?;
                if let Some(fp_name) = strings.get(&fp_str_key) {
                    if !fp_name.is_empty() {
                        footprint = fp_name.clone();
                    }
                }
                // Transform footprint local bounding box (at +16..+28) into board world space.
                let lx1 = (r.i32(rec2b.offset + 16)? as f64) * unit_scale_mm;
                let ly1 = (r.i32(rec2b.offset + 20)? as f64) * unit_scale_mm;
                let lx2 = (r.i32(rec2b.offset + 24)? as f64) * unit_scale_mm;
                let ly2 = (r.i32(rec2b.offset + 28)? as f64) * unit_scale_mm;
                if (lx2 - lx1).abs() > 0.001 || (ly2 - ly1).abs() > 0.001 {
                    let rad = rotation_deg.to_radians();
                    let cos_a = rad.cos();
                    let sin_a = rad.sin();
                    let x_sign = if side == BoardSide::Bottom { -1.0 } else { 1.0 };
                    for &(cx, cy) in &[(lx1, ly1), (lx2, ly1), (lx2, ly2), (lx1, ly2)] {
                        let mx = cx * x_sign;
                        let wx = x_mm + mx * cos_a - cy * sin_a;
                        let wy = y_mm + mx * sin_a + cy * cos_a;
                        comp_bbox.expand_point(wx, wy);
                    }
                }
            }
        }

        let comp_idx = components.len();
        if x2d_key != 0 {
            x2d_to_comp_idx.insert(x2d_key, comp_idx);
        }
        x07_to_comp_idx.insert(rec.key, comp_idx);

        components.push(Component {
            id: comp_idx as u32,
            refdes,
            part_value,
            device_name,
            footprint,
            side,
            x: x_mm,
            y: y_mm,
            rotation_deg,
            bbox: comp_bbox,
            pad_indices: Vec::new(),
        });
    }

    // 3. Process all `x32` pad records: distinguish placed pads (parent = `x2D`) from
    //    footprint template pads (parent = `x2B`).
    let x32_recs = by_opcode.get(&0x32).map(|v| v.as_slice()).unwrap_or(&[]);
    let total_x32_count = x32_recs.len();
    let mut placed_pad_count = 0usize;
    let mut template_pad_count = 0usize;
    let mut pads: Vec<Pad> = Vec::with_capacity(total_x32_count);

    for rec in x32_recs {
        let base = rec.offset;
        let x04_key = r.u32(base + 12)?;
        let parent_key = r.u32(base + 28)?;
        let x0d_key = r.u32(base + 36)?;
        let x07_key = r.u32(base + 56)?;

        // Check whether this pad is a placed board pad or an unplaced footprint template pad.
        let parent_rec = by_key.get(&parent_key);
        let is_template = parent_rec.map(|pr| pr.opcode == 0x2B).unwrap_or(false)
            && !x2d_to_comp_idx.contains_key(&parent_key)
            && !x07_to_comp_idx.contains_key(&x07_key);

        if is_template {
            template_pad_count += 1;
            continue;
        }
        placed_pad_count += 1;

        // World-space pad bounding box sits directly at +68..+80 (x1, y1, x2, y2).
        let px1 = (r.i32(base + 68)? as f64) * unit_scale_mm;
        let py1 = (r.i32(base + 72)? as f64) * unit_scale_mm;
        let px2 = (r.i32(base + 76)? as f64) * unit_scale_mm;
        let py2 = (r.i32(base + 80)? as f64) * unit_scale_mm;

        // Resolve owning component (prefer x2D parent match, then direct x07 link at +56).
        let comp_idx = x2d_to_comp_idx
            .get(&parent_key)
            .or_else(|| x07_to_comp_idx.get(&x07_key))
            .copied();

        // Decode pin number string & padstack link from `x0D`.
        let mut pin_number = String::new();
        let mut ps_info: Option<PadstackInfo> = None;
        let mut local_x = 0.0;
        let mut local_y = 0.0;
        if let Some(rec0d) = by_key.get(&x0d_key).filter(|rd| rd.opcode == 0x0D) {
            let pin_str_key = r.u32(rec0d.offset + 8)?;
            if let Some(s) = strings.get(&pin_str_key) {
                pin_number = s.clone();
            }
            local_x = (r.i32(rec0d.offset + 16)? as f64) * unit_scale_mm;
            local_y = (r.i32(rec0d.offset + 20)? as f64) * unit_scale_mm;
            let x1c_key = r.u32(rec0d.offset + 24)?;
            ps_info = padstacks.get(&x1c_key).copied();
        }
        if pin_number.is_empty() {
            pin_number = format!("{}", pads.len() + 1);
        }

        // Compute pad center & dimensions; if world bbox is zero, transform local pin coords.
        let (mut cx, mut cy, mut w, mut h) = if px1 != 0.0 || py1 != 0.0 || px2 != 0.0 || py2 != 0.0
        {
            (
                (px1 + px2) * 0.5,
                (py1 + py2) * 0.5,
                (px2 - px1).abs(),
                (py2 - py1).abs(),
            )
        } else if let Some(ci) = comp_idx {
            let c = &components[ci];
            let rad = c.rotation_deg.to_radians();
            let x_sign = if c.side == BoardSide::Bottom { -1.0 } else { 1.0 };
            let mx = local_x * x_sign;
            let wx = c.x + mx * rad.cos() - local_y * rad.sin();
            let wy = c.y + mx * rad.sin() + local_y * rad.cos();
            let pw = ps_info.map(|p| p.fallback_width_mm).unwrap_or(0.5);
            let ph = ps_info.map(|p| p.fallback_height_mm).unwrap_or(0.5);
            (wx, wy, pw, ph)
        } else {
            (0.0, 0.0, 0.4, 0.4)
        };

        if w < 0.05 {
            w = ps_info.map(|p| p.fallback_width_mm).unwrap_or(0.35);
        }
        if h < 0.05 {
            h = ps_info.map(|p| p.fallback_height_mm).unwrap_or(0.35);
        }
        if !cx.is_finite() {
            cx = 0.0;
        }
        if !cy.is_finite() {
            cy = 0.0;
        }

        // Resolve net membership (`x32 +12 -> x04 -> x1B`).
        let net_idx = resolve_x04_net(x04_key);
        let net_name = net_idx.map(|ni| nets[ni].name.clone());

        let (component_refdes, side, rotation_deg) = if let Some(ci) = comp_idx {
            let c = &components[ci];
            (c.refdes.clone(), c.side, c.rotation_deg)
        } else {
            // Standalone board pad (e.g. testpoint or mechanical mounting hole without x07)
            let side = if let Some(rec2d) = parent_rec.filter(|pr| pr.opcode == 0x2D) {
                if (r.u16(rec2d.offset + 2).unwrap_or(0) & 1) != 0 {
                    BoardSide::Bottom
                } else {
                    BoardSide::Top
                }
            } else {
                BoardSide::Top
            };
            (String::new(), side, 0.0)
        };

        let shape = ps_info.map(|p| p.shape).unwrap_or_else(|| {
            if (w - h).abs() < 0.02 {
                PadShape::Circle
            } else {
                PadShape::Rect
            }
        });
        let is_through_hole = ps_info.map(|p| p.is_through_hole).unwrap_or(false);
        let drill_mm = ps_info.map(|p| p.drill_mm).unwrap_or(0.0);

        let pad_idx = pads.len();
        pads.push(Pad {
            id: pad_idx as u32,
            pin_number,
            component_refdes,
            net_name,
            side,
            is_through_hole,
            x: cx,
            y: cy,
            width: w,
            height: h,
            rotation_deg,
            shape,
            drill_mm,
        });

        if let Some(ci) = comp_idx {
            components[ci].pad_indices.push(pad_idx);
            // Expand component bounding box to enclose all of its pads cleanly.
            components[ci]
                .bbox
                .expand_point(cx - w * 0.5, cy - h * 0.5);
            components[ci]
                .bbox
                .expand_point(cx + w * 0.5, cy + h * 0.5);
        }
        if let Some(ni) = net_idx {
            nets[ni].pad_indices.push(pad_idx);
        }
    }

    // Ensure every component has a valid bounding box even if it has zero pads.
    for comp in &mut components {
        if !comp.bbox.is_valid() {
            comp.bbox.expand_point(comp.x - 0.5, comp.y - 0.5);
            comp.bbox.expand_point(comp.x + 0.5, comp.y + 0.5);
        }
        // Sort pins naturally (numeric pin numbers first, then alphanumeric like A1, B2).
        comp.pad_indices.sort_by(|&a, &b| {
            natural_pin_cmp(&pads[a].pin_number, &pads[b].pin_number)
        });
    }

    Ok((
        components,
        pads,
        placed_pad_count,
        template_pad_count,
        total_x32_count,
    ))
}

/// Derives a concise value string from a raw device identifier when no `VALUE` property exists.
/// Example: `"CAP_NON-POL_BGM_C0402_*1.6P/50V"` -> `"1.6P/50V"`.
fn derive_value_from_device(device_name: &str) -> String {
    if let Some(pos) = device_name.rfind('*') {
        let tail = device_name[pos + 1..].trim();
        if !tail.is_empty() {
            return tail.to_string();
        }
    }
    device_name.to_string()
}

/// Natural ordering comparator for pin identifiers (`"1" < "2" < "10" < "A1" < "A2" < "A10"`).
fn natural_pin_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.parse::<u32>(), b.parse::<u32>()) {
        (Ok(na), Ok(nb)) => na.cmp(&nb),
        (Ok(_), Err(_)) => std::cmp::Ordering::Less,
        (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
        (Err(_), Err(_)) => {
            fn split(s: &str) -> (&str, Option<u32>) {
                let idx = s.find(|c: char| c.is_ascii_digit()).unwrap_or(s.len());
                (&s[..idx], s[idx..].parse::<u32>().ok())
            }
            let (pa, na) = split(a);
            let (pb, nb) = split(b);
            pa.cmp(pb).then_with(|| na.cmp(&nb)).then_with(|| a.cmp(b))
        }
    }
}

/// Extracts all inter-layer vias (`x33`).
fn extract_vias(
    r: &BinReader<'_>,
    by_opcode: &HashMap<u8, Vec<RawRecord>>,
    nets: &mut [Net],
    resolve_x04_net: &impl Fn(u32) -> Option<usize>,
    padstacks: &HashMap<u32, PadstackInfo>,
    layer_count: usize,
    unit_scale_mm: f64,
) -> Result<Vec<Via>, ParseError> {
    let x33_recs = by_opcode.get(&0x33).map(|v| v.as_slice()).unwrap_or(&[]);
    let mut vias = Vec::with_capacity(x33_recs.len());
    let last_layer = layer_count.saturating_sub(1);

    for rec in x33_recs {
        let base = rec.offset;
        let x04_key = r.u32(base + 12)?;
        let x = (r.i32(base + 32)? as f64) * unit_scale_mm;
        let y = (r.i32(base + 36)? as f64) * unit_scale_mm;
        let x1c_key = r.u32(base + 44)?;

        // Bounding box at +64..+76 yields exact outer annular diameter.
        let bx1 = (r.i32(base + 64)? as f64) * unit_scale_mm;
        let by1 = (r.i32(base + 68)? as f64) * unit_scale_mm;
        let bx2 = (r.i32(base + 72)? as f64) * unit_scale_mm;
        let by2 = (r.i32(base + 76)? as f64) * unit_scale_mm;
        let mut outer_diameter = (bx2 - bx1).abs().max((by2 - by1).abs());

        let ps = padstacks.get(&x1c_key).copied();
        if outer_diameter < 0.05 {
            outer_diameter = ps.map(|p| p.fallback_width_mm).unwrap_or(0.45);
        }
        let drill_diameter = ps
            .map(|p| p.drill_mm)
            .filter(|&d| d > 0.01 && d < outer_diameter)
            .unwrap_or(outer_diameter * 0.45);

        let net_idx = resolve_x04_net(x04_key);
        let net_name = net_idx.map(|ni| nets[ni].name.clone());

        let via_idx = vias.len();
        vias.push(Via {
            id: via_idx as u32,
            net_name,
            x,
            y,
            outer_diameter,
            drill_diameter,
            start_layer: 0,
            end_layer: last_layer,
        });

        if let Some(ni) = net_idx {
            nets[ni].via_indices.push(via_idx);
        }
    }

    Ok(vias)
}

/// Decodes a linked chain of graphic segments (`x15`, `x16`, `x17`) and arcs (`x01`)
/// starting at `head_key` until returning to `owner_key` or `0`.
fn walk_graphic_chain(
    r: &BinReader<'_>,
    by_key: &HashMap<u32, RawRecord>,
    head_key: u32,
    owner_key: u32,
    unit_scale_mm: f64,
    out_segs: &mut Vec<TrackSegment>,
    out_arcs: &mut Vec<TrackArc>,
) -> Result<(), ParseError> {
    let mut cur = head_key;
    let mut visited: HashSet<u32> = HashSet::new();
    // Guard against malformed loops in corrupted files.
    let mut steps = 0usize;

    while cur != 0 && cur != owner_key && steps < 100_000 {
        if !visited.insert(cur) {
            break;
        }
        steps += 1;

        let Some(rec) = by_key.get(&cur) else {
            break;
        };
        let base = rec.offset;
        match rec.opcode {
            // Straight line segment: +24 width, +28 x1, +32 y1, +36 x2, +40 y2
            0x15 | 0x16 | 0x17 => {
                let width = (r.i32(base + 24)?.abs() as f64) * unit_scale_mm;
                let x1 = (r.i32(base + 28)? as f64) * unit_scale_mm;
                let y1 = (r.i32(base + 32)? as f64) * unit_scale_mm;
                let x2 = (r.i32(base + 36)? as f64) * unit_scale_mm;
                let y2 = (r.i32(base + 40)? as f64) * unit_scale_mm;
                out_segs.push(TrackSegment {
                    x1,
                    y1,
                    x2,
                    y2,
                    width: width.max(0.05),
                });
            }
            // Circular arc: +24 width, +28/+32 start XY, +36/+40 end XY,
            // +44 cx (swapped f64), +52 cy (swapped f64), +60 radius (swapped f64)
            0x01 => {
                let width = (r.i32(base + 24)?.abs() as f64) * unit_scale_mm;
                let sx = (r.i32(base + 28)? as f64) * unit_scale_mm;
                let sy = (r.i32(base + 32)? as f64) * unit_scale_mm;
                let ex = (r.i32(base + 36)? as f64) * unit_scale_mm;
                let ey = (r.i32(base + 40)? as f64) * unit_scale_mm;
                let cx = r.swapped_f64(base + 44)? * unit_scale_mm;
                let cy = r.swapped_f64(base + 52)? * unit_scale_mm;
                let radius = r.swapped_f64(base + 60)?.abs() * unit_scale_mm;

                if cx.is_finite() && cy.is_finite() && radius.is_finite() && radius > 0.0001 {
                    let start_angle_rad = (sy - cy).atan2(sx - cx);
                    let mut end_angle_rad = (ey - cy).atan2(ex - cx);
                    // Full circle when start and end endpoints coincide.
                    if (sx - ex).abs() < 1e-4 && (sy - ey).abs() < 1e-4 {
                        end_angle_rad = start_angle_rad + TAU;
                    }
                    // Bit 0x01 in subtype byte (+2/+3) can mark CW vs CCW; default CCW.
                    let subtype = r.u16(base + 2)?;
                    let ccw = (subtype & 0x0001) == 0;
                    out_arcs.push(TrackArc {
                        cx,
                        cy,
                        radius,
                        start_angle_rad,
                        end_angle_rad,
                        ccw,
                        width: width.max(0.05),
                    });
                }
            }
            _ => {}
        }

        // Next record in the graphic chain sits at +8.
        cur = r.u32(base + 8)?;
    }

    Ok(())
}

/// Extracts the mechanical board outline (`x28` class `0x01`, subclass `0xEA` / `0xFD`)
/// and copper pours / filled shapes (`x28` class `0x06`, subclass `0..layer_count`).
fn extract_outline_and_pours(
    r: &BinReader<'_>,
    by_opcode: &HashMap<u8, Vec<RawRecord>>,
    by_key: &HashMap<u32, RawRecord>,
    nets: &mut [Net],
    resolve_x04_net: &impl Fn(u32) -> Option<usize>,
    layer_count: usize,
    unit_scale_mm: f64,
) -> Result<(Vec<OutlineSegment>, Vec<CopperPour>), ParseError> {
    let mut outline_ea: Vec<OutlineSegment> = Vec::new();
    let mut outline_fd: Vec<OutlineSegment> = Vec::new();
    let mut pours: Vec<CopperPour> = Vec::new();

    let Some(x28_recs) = by_opcode.get(&0x28) else {
        return Ok((Vec::new(), pours));
    };

    for rec in x28_recs {
        let base = rec.offset;
        let class = r.u8(base + 2)?;
        let subclass = r.u8(base + 3)?;
        let chain_head = r.u32(base + 40)?;
        if chain_head == 0 {
            continue;
        }

        // Class 0x01 = Board Geometry; subclass 0xEA = Design Outline, 0xFD = Outline
        if class == 0x01 && (subclass == 0xEA || subclass == 0xFD) {
            let mut segs = Vec::new();
            let mut arcs = Vec::new();
            walk_graphic_chain(r, by_key, chain_head, rec.key, unit_scale_mm, &mut segs, &mut arcs)?;
            let target = if subclass == 0xEA {
                &mut outline_ea
            } else {
                &mut outline_fd
            };
            for s in segs {
                target.push(OutlineSegment::Line {
                    x1: s.x1,
                    y1: s.y1,
                    x2: s.x2,
                    y2: s.y2,
                });
            }
            for a in arcs {
                target.push(OutlineSegment::Arc {
                    cx: a.cx,
                    cy: a.cy,
                    radius: a.radius,
                    start_angle_rad: a.start_angle_rad,
                    end_angle_rad: a.end_angle_rad,
                    ccw: a.ccw,
                });
            }
        } else if class == 0x06 && (subclass as usize) < layer_count {
            // Class 0x06 = Etch (Copper Pours / Polygons)
            let parent_key = r.u32(base + 12)?;
            // Skip footprint-local shapes (parent = x2B) whose coordinates are unplaced local coords.
            if by_key.get(&parent_key).map(|pr| pr.opcode == 0x2B).unwrap_or(false) {
                continue;
            }
            let net_idx = resolve_x04_net(parent_key);
            let net_name = net_idx.map(|ni| nets[ni].name.clone());

            let mut segs = Vec::new();
            let mut arcs = Vec::new();
            walk_graphic_chain(r, by_key, chain_head, rec.key, unit_scale_mm, &mut segs, &mut arcs)?;
            if segs.is_empty() && arcs.is_empty() {
                continue;
            }

            let mut bbox = BBox::empty();
            for s in &segs {
                bbox.expand_point(s.x1, s.y1);
                bbox.expand_point(s.x2, s.y2);
            }
            for a in &arcs {
                bbox.expand_point(a.cx - a.radius, a.cy - a.radius);
                bbox.expand_point(a.cx + a.radius, a.cy + a.radius);
            }

            let pour_idx = pours.len();
            pours.push(CopperPour {
                layer_index: subclass as usize,
                net_name,
                outline_segments: segs,
                outline_arcs: arcs,
                bbox,
            });
            if let Some(ni) = net_idx {
                nets[ni].pour_indices.push(pour_idx);
            }
        }
    }

    let outline = if !outline_ea.is_empty() {
        outline_ea
    } else {
        outline_fd
    };
    Ok((outline, pours))
}

/// Extracts routed copper tracks (`x05`) across all copper layers.
fn extract_tracks(
    r: &BinReader<'_>,
    by_opcode: &HashMap<u8, Vec<RawRecord>>,
    by_key: &HashMap<u32, RawRecord>,
    nets: &mut [Net],
    resolve_x04_net: &impl Fn(u32) -> Option<usize>,
    layer_count: usize,
    unit_scale_mm: f64,
) -> Result<Vec<CopperTrack>, ParseError> {
    let x05_recs = by_opcode.get(&0x05).map(|v| v.as_slice()).unwrap_or(&[]);
    let mut tracks = Vec::with_capacity(x05_recs.len());

    for rec in x05_recs {
        let base = rec.offset;
        let class = r.u8(base + 2)?;
        let layer_byte = r.u8(base + 3)? as usize;
        // Etch tracks have class 0x06 and layer_byte within the stackup range.
        if class != 0x06 || layer_byte >= layer_count {
            continue;
        }
        let x04_key = r.u32(base + 12)?;
        // First segment/arc in the track chain sits at +56 (V17.2+) or +48 (Pre-17.2).
        let chain_off = if rec.size >= 64 { 56 } else { 48 };
        let chain_head = r.u32(base + chain_off)?;
        if chain_head == 0 {
            continue;
        }

        let mut segments = Vec::new();
        let mut arcs = Vec::new();
        walk_graphic_chain(
            r,
            by_key,
            chain_head,
            rec.key,
            unit_scale_mm,
            &mut segments,
            &mut arcs,
        )?;
        if segments.is_empty() && arcs.is_empty() {
            continue;
        }

        let net_idx = resolve_x04_net(x04_key);
        let net_name = net_idx.map(|ni| nets[ni].name.clone());

        let track_idx = tracks.len();
        tracks.push(CopperTrack {
            layer_index: layer_byte,
            net_name,
            segments,
            arcs,
        });
        if let Some(ni) = net_idx {
            nets[ni].track_indices.push(track_idx);
        }
    }

    Ok(tracks)
}

/// Extracts board-level silkscreen and assembly text annotations (`x30` -> `x31`).
fn extract_texts(
    r: &BinReader<'_>,
    by_opcode: &HashMap<u8, Vec<RawRecord>>,
    by_key: &HashMap<u32, RawRecord>,
    unit_scale_mm: f64,
) -> Result<Vec<SilkText>, ParseError> {
    let mut texts = Vec::new();
    let Some(x30_recs) = by_opcode.get(&0x30) else {
        return Ok(texts);
    };

    for rec in x30_recs {
        let base = rec.offset;
        let class = r.u8(base + 2)?;
        let subclass = r.u8(base + 3)?;

        // Keep silkscreen / board-geometry text layers; skip internal footprint-local placeholders.
        // Classes 0x07 (Board Geometry text), 0x09 (RefDes/Silkscreen), 0x0F (Package Silk).
        if class != 0x07 && class != 0x09 && class != 0x0F {
            continue;
        }
        let x31_key = r.u32(base + 28)?;
        let Some(rec31) = by_key.get(&x31_key).filter(|r31| r31.opcode == 0x31) else {
            continue;
        };
        let slen = r.u16(rec31.offset + 22)? as usize;
        if slen == 0 || slen > 128 {
            continue;
        }
        let text = r.cstr_bounded(rec31.offset + 24, slen);
        if text.trim().is_empty() {
            continue;
        }

        let x = (r.i32(base + 40)? as f64) * unit_scale_mm;
        let y = (r.i32(base + 44)? as f64) * unit_scale_mm;
        // Odd subclass codes (e.g. 0xF9 / 0xFB / 0xEF / 0x01) typically correspond to TOP vs BOTTOM
        // mirror pairs; bit 0 distinguishes bottom silk subclasses cleanly on standard boards.
        let side = if subclass == 0xFA || subclass == 0xEE || subclass == 0xF8 {
            BoardSide::Bottom
        } else {
            BoardSide::Top
        };

        texts.push(SilkText {
            text,
            side,
            x,
            y,
            height_mm: 0.9,
            rotation_deg: 0.0,
        });
    }

    Ok(texts)
}
