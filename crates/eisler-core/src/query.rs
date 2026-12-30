//! # Generic PCB Inspection & Diagnostic Query Engine
//!
//! Pure-Rust, read-only query functions shared between the HTTP REST API and
//! the embedded MCP server (`eisler-mcp`). Zero motherboard models or designators
//! are ever hardcoded — all heuristics operate strictly on generic reference
//! designator prefixes, electrical connectivity fan-out, and component values.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::model::{BBox, BoardModel, BoardSide, Component};
use crate::spatial::SpatialIndex;

/// Compact component hit returned by `search_components` and `find_nearby_components`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentHit {
    pub refdes: String,
    pub part_value: String,
    pub footprint: String,
    pub side: BoardSide,
    pub x_mm: f64,
    pub y_mm: f64,
    pub rotation_deg: f64,
    pub pin_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance_mm: Option<f64>,
}

/// One pin row inside [`ComponentDetails`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentPinRow {
    pub pin_number: String,
    pub net_name: Option<String>,
    pub x_mm: f64,
    pub y_mm: f64,
    pub is_through_hole: bool,
}

/// Full component dossier returned by `get_component`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentDetails {
    pub refdes: String,
    pub part_value: String,
    pub device_name: String,
    pub footprint: String,
    pub side: BoardSide,
    pub x_mm: f64,
    pub y_mm: f64,
    pub rotation_deg: f64,
    pub bbox: BBox,
    pub pins: Vec<ComponentPinRow>,
}

/// Compact net hit returned by `search_nets`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetSummary {
    pub name: String,
    pub pad_count: usize,
    pub via_count: usize,
    pub track_count: usize,
    pub pour_count: usize,
}

/// One pin endpoint connected to a net.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetPinEndpoint {
    pub component_refdes: String,
    pub part_value: String,
    pub pin_number: String,
    pub side: BoardSide,
    pub x_mm: f64,
    pub y_mm: f64,
}

/// Grouped category of components sharing an electrical net (e.g. `"ICs"`, `"MOSFETs / Transistors"`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetMemberGroup {
    pub category: String,
    pub pins: Vec<NetPinEndpoint>,
}

/// Complete electrical connectivity report for one net returned by `get_net`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetDetails {
    pub name: String,
    pub pad_count: usize,
    pub via_count: usize,
    pub track_count: usize,
    pub pour_count: usize,
    pub pins: Vec<NetPinEndpoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grouped: Option<Vec<NetMemberGroup>>,
}

/// One generic power landmark (inductor, shunt/sense resistor, jumper/0-ohm link).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerLandmark {
    pub category: String,
    pub refdes: String,
    pub part_value: String,
    pub footprint: String,
    pub side: BoardSide,
    pub x_mm: f64,
    pub y_mm: f64,
    pub connected_nets: Vec<String>,
}

/// Heuristic power-rail & landmark report returned by `list_power_landmarks`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerLandmarksReport {
    pub inductors: Vec<PowerLandmark>,
    pub sense_resistors: Vec<PowerLandmark>,
    pub jumpers_and_zero_ohm: Vec<PowerLandmark>,
    pub high_fanout_power_nets: Vec<NetSummary>,
}

/// Rounds a millimeter float cleanly to 3 decimal places (`0.001 mm` = 1 µm) for readable output.
#[inline]
fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Fuzzy / ranked search across component RefDes, part value, device name, and footprint.
pub fn search_components(
    board: &BoardModel,
    query: &str,
    side_filter: Option<BoardSide>,
    limit: usize,
) -> Vec<ComponentHit> {
    let q = query.trim().to_ascii_uppercase();
    let max_results = limit.clamp(1, 500);

    let mut scored: Vec<(i32, &Component)> = board
        .components
        .iter()
        .filter(|c| side_filter.map(|s| c.side == s).unwrap_or(true))
        .filter_map(|c| {
            if q.is_empty() {
                return Some((10, c));
            }
            let r_up = c.refdes.to_ascii_uppercase();
            let v_up = c.part_value.to_ascii_uppercase();
            let f_up = c.footprint.to_ascii_uppercase();
            let d_up = c.device_name.to_ascii_uppercase();

            // Rank exact RefDes matches highest, then RefDes prefix, then substring matches.
            let score = if r_up == q {
                1000
            } else if r_up.starts_with(&q) {
                800 - (r_up.len() as i32)
            } else if r_up.contains(&q) {
                600
            } else if v_up.contains(&q) {
                450
            } else if f_up.contains(&q) {
                350
            } else if d_up.contains(&q) {
                250
            } else if subsequence_match(&r_up, &q) {
                150
            } else {
                return None;
            };
            Some((score, c))
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.refdes.cmp(&b.1.refdes)));
    scored
        .into_iter()
        .take(max_results)
        .map(|(_, c)| component_to_hit(c, None))
        .collect()
}

/// Returns complete geometry and pin-to-net table for a single component by RefDes.
pub fn get_component(board: &BoardModel, refdes: &str) -> Option<ComponentDetails> {
    let comp = board.find_component(refdes)?;
    let pins = comp
        .pad_indices
        .iter()
        .map(|&pi| {
            let p = &board.pads[pi];
            ComponentPinRow {
                pin_number: p.pin_number.clone(),
                net_name: p.net_name.clone(),
                x_mm: round3(p.x),
                y_mm: round3(p.y),
                is_through_hole: p.is_through_hole,
            }
        })
        .collect();

    Some(ComponentDetails {
        refdes: comp.refdes.clone(),
        part_value: comp.part_value.clone(),
        device_name: comp.device_name.clone(),
        footprint: comp.footprint.clone(),
        side: comp.side,
        x_mm: round3(comp.x),
        y_mm: round3(comp.y),
        rotation_deg: round3(comp.rotation_deg),
        bbox: comp.bbox,
        pins,
    })
}

/// Searches electrical nets by name substring / pattern, filtered by minimum connected pad count.
pub fn search_nets(
    board: &BoardModel,
    query: &str,
    min_pads: usize,
    limit: usize,
) -> Vec<NetSummary> {
    let q = query.trim().to_ascii_uppercase();
    let max_results = limit.clamp(1, 500);

    let mut scored: Vec<(i32, NetSummary)> = board
        .nets
        .iter()
        .filter(|n| n.pad_indices.len() >= min_pads)
        .filter_map(|n| {
            let n_up = n.name.to_ascii_uppercase();
            let score = if q.is_empty() {
                n.pad_indices.len() as i32
            } else if n_up == q {
                100_000
            } else if n_up.starts_with(&q) {
                50_000 + n.pad_indices.len() as i32
            } else if n_up.contains(&q) {
                10_000 + n.pad_indices.len() as i32
            } else if subsequence_match(&n_up, &q) {
                1_000 + n.pad_indices.len() as i32
            } else {
                return None;
            };
            Some((
                score,
                NetSummary {
                    name: n.name.clone(),
                    pad_count: n.pad_indices.len(),
                    via_count: n.via_indices.len(),
                    track_count: n.track_indices.len(),
                    pour_count: n.pour_indices.len(),
                },
            ))
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    scored.into_iter().take(max_results).map(|(_, s)| s).collect()
}

/// Returns all pins connected to a net, optionally grouped by generic component category
/// (ICs, Transistors/MOSFETs, Inductors, Jumpers/0Ω links, Connectors, Resistors, Capacitors, etc.).
pub fn get_net(board: &BoardModel, net_name: &str, group_by_type: bool) -> Option<NetDetails> {
    let net = board.find_net(net_name)?;

    let mut pins: Vec<NetPinEndpoint> = net
        .pad_indices
        .iter()
        .map(|&pi| {
            let p = &board.pads[pi];
            let part_value = board
                .find_component(&p.component_refdes)
                .map(|c| c.part_value.clone())
                .unwrap_or_default();
            NetPinEndpoint {
                component_refdes: p.component_refdes.clone(),
                part_value,
                pin_number: p.pin_number.clone(),
                side: p.side,
                x_mm: round3(p.x),
                y_mm: round3(p.y),
            }
        })
        .collect();

    pins.sort_by(|a, b| {
        a.component_refdes
            .cmp(&b.component_refdes)
            .then_with(|| a.pin_number.cmp(&b.pin_number))
    });

    let grouped = if group_by_type {
        let mut buckets: BTreeMap<(u8, &'static str), Vec<NetPinEndpoint>> = BTreeMap::new();
        for ep in &pins {
            let cat = classify_refdes(&ep.component_refdes, &ep.part_value);
            buckets.entry(cat).or_default().push(ep.clone());
        }
        Some(
            buckets
                .into_iter()
                .map(|((_, label), list)| NetMemberGroup {
                    category: label.to_string(),
                    pins: list,
                })
                .collect(),
        )
    } else {
        None
    };

    Some(NetDetails {
        name: net.name.clone(),
        pad_count: net.pad_indices.len(),
        via_count: net.via_indices.len(),
        track_count: net.track_indices.len(),
        pour_count: net.pour_indices.len(),
        pins,
        grouped,
    })
}

/// Lists all components within `radius_mm` of a reference component (`refdes`), on TOP and/or BOT.
pub fn find_nearby_components(
    board: &BoardModel,
    spatial: &SpatialIndex,
    refdes: &str,
    radius_mm: f64,
    side_filter: Option<BoardSide>,
) -> Option<Vec<ComponentHit>> {
    let origin = board.find_component(refdes)?;
    let center = origin.bbox.center();
    let origin_upper = origin.refdes.to_ascii_uppercase();

    let hits = spatial
        .components_within_radius(center.x, center.y, radius_mm, side_filter)
        .into_iter()
        .filter_map(|(ci, dist)| {
            let c = &board.components[ci];
            if c.refdes.to_ascii_uppercase() == origin_upper {
                return None;
            }
            Some(component_to_hit(c, Some(round3(dist))))
        })
        .collect();

    Some(hits)
}

/// Performs a generic heuristic scan for power-distribution landmarks on any motherboard:
/// - Power inductors (`PL*`, `L*` with µH/mH/choke values)
/// - Current-sense / shunt resistors (`PR*`, `R*` with mΩ / `0.01` / `R010` values)
/// - Isolation jumpers & 0Ω links (`JP*`, `PJ*`, `JUMPER`, or `0R` / `0OHM` resistors)
/// - High-fanout power nets (`GND`, `VCC`, `VDD`, `VIN`, `+3V`, `+5V`, `+1V`, `VBUS`, etc.)
pub fn list_power_landmarks(board: &BoardModel) -> PowerLandmarksReport {
    let mut inductors = Vec::new();
    let mut sense_resistors = Vec::new();
    let mut jumpers_and_zero_ohm = Vec::new();

    for c in &board.components {
        let prefix = refdes_alpha_prefix(&c.refdes);
        let val_up = c.part_value.to_ascii_uppercase();
        let dev_up = c.device_name.to_ascii_uppercase();

        let make_landmark = |cat: &str| {
            let mut nets: Vec<String> = c
                .pad_indices
                .iter()
                .filter_map(|&pi| board.pads[pi].net_name.clone())
                .collect();
            nets.sort();
            nets.dedup();
            PowerLandmark {
                category: cat.to_string(),
                refdes: c.refdes.clone(),
                part_value: c.part_value.clone(),
                footprint: c.footprint.clone(),
                side: c.side,
                x_mm: round3(c.x),
                y_mm: round3(c.y),
                connected_nets: nets,
            }
        };

        if matches!(prefix.as_str(), "PL" | "L" | "FL" | "FB") {
            inductors.push(make_landmark("Inductor / Ferrite"));
        } else if matches!(prefix.as_str(), "JP" | "PJ" | "PJP" | "SH")
            || (matches!(prefix.as_str(), "R" | "PR")
                && (val_up == "0"
                    || val_up == "0R"
                    || val_up == "0OHM"
                    || val_up.starts_with("0_0")
                    || val_up.starts_with("0R_")
                    || val_up.contains("0OHM")
                    || val_up.contains("0 OHM")))
        {
            jumpers_and_zero_ohm.push(make_landmark("Jumper / 0-Ohm Link"));
        } else if matches!(prefix.as_str(), "R" | "PR" | "RS" | "CS")
            && (val_up.contains("MOHM")
                || val_up.contains("M OHM")
                || val_up.contains("R005")
                || val_up.contains("R010")
                || val_up.contains("R020")
                || val_up.contains("0.01")
                || val_up.contains("0.005")
                || dev_up.contains("SENSE")
                || dev_up.contains("SHUNT"))
        {
            sense_resistors.push(make_landmark("Current-Sense Resistor"));
        }
    }

    // Identify high-fanout power & ground nets generically by name token or large fanout.
    let mut power_nets: Vec<NetSummary> = board
        .nets
        .iter()
        .filter(|n| {
            let u = n.name.to_ascii_uppercase();
            let looks_power = u == "GND"
                || u.contains("GND")
                || u.contains("VCC")
                || u.contains("VDD")
                || u.contains("VIN")
                || u.contains("VBUS")
                || u.contains("VBAT")
                || u.contains("PWR")
                || u.contains("VTT")
                || u.starts_with('+')
                || u.contains("3V3")
                || u.contains("5V")
                || u.contains("12V")
                || u.contains("19V")
                || u.contains("1V");
            n.pad_indices.len() >= 4 && (looks_power || n.pad_indices.len() >= 20)
        })
        .map(|n| NetSummary {
            name: n.name.clone(),
            pad_count: n.pad_indices.len(),
            via_count: n.via_indices.len(),
            track_count: n.track_indices.len(),
            pour_count: n.pour_indices.len(),
        })
        .collect();

    power_nets.sort_by(|a, b| b.pad_count.cmp(&a.pad_count).then_with(|| a.name.cmp(&b.name)));
    power_nets.truncate(40);
    inductors.truncate(80);
    sense_resistors.truncate(60);
    jumpers_and_zero_ohm.truncate(80);

    PowerLandmarksReport {
        inductors,
        sense_resistors,
        jumpers_and_zero_ohm,
        high_fanout_power_nets: power_nets,
    }
}

/// Converts a [`Component`] into a compact [`ComponentHit`].
fn component_to_hit(c: &Component, distance_mm: Option<f64>) -> ComponentHit {
    ComponentHit {
        refdes: c.refdes.clone(),
        part_value: c.part_value.clone(),
        footprint: c.footprint.clone(),
        side: c.side,
        x_mm: round3(c.x),
        y_mm: round3(c.y),
        rotation_deg: round3(c.rotation_deg),
        pin_count: c.pad_indices.len(),
        distance_mm,
    }
}

/// Extracts the leading alphabetic prefix of a reference designator (`"PU102"` -> `"PU"`).
fn refdes_alpha_prefix(refdes: &str) -> String {
    refdes
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect::<String>()
        .to_ascii_uppercase()
}

/// Classifies a reference designator into an ordered repair-bench category for net grouping.
fn classify_refdes(refdes: &str, part_value: &str) -> (u8, &'static str) {
    let p = refdes_alpha_prefix(refdes);
    let v = part_value.to_ascii_uppercase();
    match p.as_str() {
        "U" | "PU" | "IC" => (1, "ICs / Controllers"),
        "Q" | "PQ" | "M" => (2, "Transistors / MOSFETs"),
        "L" | "PL" | "FB" | "FL" => (3, "Inductors / Ferrites"),
        "JP" | "PJ" | "PJP" | "F" | "PF" => (4, "Jumpers / Fuses"),
        "D" | "PD" | "ZD" | "LED" => (5, "Diodes / ESD"),
        "J" | "CN" | "CON" | "P" | "USB" | "X" => (6, "Connectors / Headers"),
        "Y" | "XT" | "OSC" => (7, "Crystals / Oscillators"),
        "R" | "PR" | "RN" | "RP" => {
            if v == "0" || v == "0R" || v.contains("0OHM") {
                (4, "Jumpers / 0-Ohm Links")
            } else {
                (8, "Resistors")
            }
        }
        "C" | "PC" | "EC" => (9, "Capacitors"),
        "TP" | "H" | "MH" => (10, "Test Points / Mounting"),
        _ => (11, "Other"),
    }
}

/// Simple ordered-character subsequence matcher for fuzzy `Ctrl+K` queries.
fn subsequence_match(haystack: &str, needle: &str) -> bool {
    let mut hi = haystack.chars();
    for nc in needle.chars() {
        if !hi.any(|hc| hc == nc) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::brd_writer::{
        encode_synthetic_brd, SynthComponentSpec, SynthPinSpec, SynthPourSpec, SynthTextSpec,
        SynthTrackSpec, SynthViaSpec, SyntheticBoardSpec,
    };
    use crate::formats::parse_auto;
    use crate::model::PadShape;

    /// Builds a tiny, self-contained synthetic `.brd` in memory and verifies full round-trip
    /// binary encoding, 100% byte parsing, spatial hit-testing, and net/component queries.
    #[test]
    fn synthetic_roundtrip_parser_and_queries() {
        let spec = SyntheticBoardSpec {
            layers: vec![
                "TOP".into(),
                "GND".into(),
                "PWR".into(),
                "BOTTOM".into(),
            ],
            outline_polygon_mm: vec![(0.0, 0.0), (50.0, 0.0), (50.0, 40.0), (0.0, 40.0)],
            components: vec![
                SynthComponentSpec {
                    refdes: "U1".into(),
                    part_value: "TPS51225C".into(),
                    device_name: "TI_TPS51225C_QFN20".into(),
                    footprint: "QFN-20".into(),
                    side: BoardSide::Top,
                    x_mm: 20.0,
                    y_mm: 20.0,
                    rotation_deg: 0.0,
                    body_w_mm: 4.0,
                    body_h_mm: 4.0,
                    pins: vec![
                        SynthPinSpec {
                            pin_number: "1".into(),
                            local_x_mm: -1.5,
                            local_y_mm: 0.0,
                            width_mm: 0.6,
                            height_mm: 0.35,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("+3V3_ALW".into()),
                        },
                        SynthPinSpec {
                            pin_number: "2".into(),
                            local_x_mm: 1.5,
                            local_y_mm: 0.0,
                            width_mm: 0.6,
                            height_mm: 0.35,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("GND".into()),
                        },
                    ],
                },
                SynthComponentSpec {
                    refdes: "L1".into(),
                    part_value: "3.3uH".into(),
                    device_name: "IND_3R3_SRP6540".into(),
                    footprint: "IND_6540".into(),
                    side: BoardSide::Top,
                    x_mm: 28.0,
                    y_mm: 20.0,
                    rotation_deg: 0.0,
                    body_w_mm: 6.5,
                    body_h_mm: 6.5,
                    pins: vec![
                        SynthPinSpec {
                            pin_number: "1".into(),
                            local_x_mm: -2.5,
                            local_y_mm: 0.0,
                            width_mm: 1.5,
                            height_mm: 2.5,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("+3V3_ALW".into()),
                        },
                        SynthPinSpec {
                            pin_number: "2".into(),
                            local_x_mm: 2.5,
                            local_y_mm: 0.0,
                            width_mm: 1.5,
                            height_mm: 2.5,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("+3V3_SW".into()),
                        },
                    ],
                },
                SynthComponentSpec {
                    refdes: "C1".into(),
                    part_value: "100nF 16V".into(),
                    device_name: "CAP_C0402_100NF".into(),
                    footprint: "C0402".into(),
                    side: BoardSide::Bottom,
                    x_mm: 20.0,
                    y_mm: 20.0,
                    rotation_deg: 90.0,
                    body_w_mm: 1.0,
                    body_h_mm: 0.5,
                    pins: vec![
                        SynthPinSpec {
                            pin_number: "1".into(),
                            local_x_mm: -0.45,
                            local_y_mm: 0.0,
                            width_mm: 0.5,
                            height_mm: 0.5,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("+3V3_ALW".into()),
                        },
                        SynthPinSpec {
                            pin_number: "2".into(),
                            local_x_mm: 0.45,
                            local_y_mm: 0.0,
                            width_mm: 0.5,
                            height_mm: 0.5,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("GND".into()),
                        },
                    ],
                },
            ],
            vias: vec![SynthViaSpec {
                net_name: "GND".into(),
                x_mm: 23.0,
                y_mm: 20.0,
                outer_mm: 0.6,
                drill_mm: 0.3,
            }],
            tracks: vec![SynthTrackSpec {
                layer_index: 0,
                net_name: "+3V3_ALW".into(),
                width_mm: 0.4,
                points_mm: vec![(18.5, 20.0), (25.5, 20.0)],
            }],
            pours: vec![SynthPourSpec {
                layer_index: 1,
                net_name: "GND".into(),
                polygon_mm: vec![(2.0, 2.0), (48.0, 2.0), (48.0, 38.0), (2.0, 38.0)],
            }],
            texts: vec![SynthTextSpec {
                text: "EISLER SYNTH TEST".into(),
                side: BoardSide::Top,
                x_mm: 5.0,
                y_mm: 5.0,
            }],
        };

        let bytes = encode_synthetic_brd(&spec);
        let board = parse_auto(&bytes, "synth_test", "memory://synth_test.brd").unwrap();

        assert_eq!(board.stats.bytes_parsed, bytes.len());
        assert_eq!(board.layers.len(), 4);
        assert_eq!(board.components.len(), 3);
        assert_eq!(board.pads.len(), 6);
        assert_eq!(board.vias.len(), 1);
        assert_eq!(board.tracks.len(), 1);
        assert_eq!(board.pours.len(), 1);
        assert_eq!(board.outline.len(), 4);
        assert!((board.bbox.width() - 50.0).abs() < 0.05);
        assert!((board.bbox.height() - 40.0).abs() < 0.05);

        let spatial = SpatialIndex::build(&board);
        let u1 = get_component(&board, "u1").unwrap();
        assert_eq!(u1.part_value, "TPS51225C");
        assert_eq!(u1.pins.len(), 2);

        let net_3v3 = get_net(&board, "+3v3_alw", true).unwrap();
        assert_eq!(net_3v3.pad_count, 3);
        assert!(net_3v3.grouped.as_ref().unwrap().len() >= 3);

        let nearby = find_nearby_components(&board, &spatial, "U1", 10.0, None).unwrap();
        assert_eq!(nearby.len(), 2); // C1 (directly underneath) and L1 (8mm away)

        let landmarks = list_power_landmarks(&board);
        assert_eq!(landmarks.inductors.len(), 1);
        assert_eq!(landmarks.inductors[0].refdes, "L1");
    }
}
