//! # E.I.S.L.E.R. Atlas-M1 Rev 1.0 — Synthetic Reference Motherboard Generator
//!
//! Generates `examples/eisler-atlas-m1.brd` — a 100% invented, original, yet
//! electrically coherent 4-layer Mini-ITX embedded motherboard (170 mm × 170 mm)
//! populated exclusively with **real electronic component part numbers**,
//! authentic datasheet feedback ratios, proper power sequencing, decoupling
//! capacitors on both TOP and BOTTOM sides, DDR4 termination, PCIe AC coupling,
//! USB-C 5.1kΩ CC pull-downs, ESD protection, copper pours, vias, and routed
//! copper tracks.
//!
//! This board contains zero proprietary layouts and exists solely so anyone
//! cloning the E.I.S.L.E.R. repository can launch the viewer and test all
//! features (layer toggles, TOP/BOT mirror, net tracing, power landmarks, and
//! MCP inspection) immediately out of the box.

use std::fs;
use std::path::Path;

use eisler_core::formats::brd_writer::{
    encode_synthetic_brd, SynthComponentSpec, SynthPinSpec, SynthPourSpec, SynthTextSpec,
    SynthTrackSpec, SynthViaSpec, SyntheticBoardSpec,
};
use eisler_core::{load_project_from_path, BoardSide, PadShape};

/// Helper to build a standard 2-terminal SMD passive (`R`, `C`, `L`, `D`, `F`, `JP`).
#[allow(clippy::too_many_arguments)]
fn smd_2pin(
    refdes: &str,
    part_value: &str,
    device_name: &str,
    footprint: &str,
    side: BoardSide,
    x_mm: f64,
    y_mm: f64,
    rotation_deg: f64,
    body_w: f64,
    body_h: f64,
    pitch: f64,
    pad_w: f64,
    pad_h: f64,
    net1: &str,
    net2: &str,
) -> SynthComponentSpec {
    SynthComponentSpec {
        refdes: refdes.into(),
        part_value: part_value.into(),
        device_name: device_name.into(),
        footprint: footprint.into(),
        side,
        x_mm,
        y_mm,
        rotation_deg,
        body_w_mm: body_w,
        body_h_mm: body_h,
        pins: vec![
            SynthPinSpec {
                pin_number: "1".into(),
                local_x_mm: -pitch * 0.5,
                local_y_mm: 0.0,
                width_mm: pad_w,
                height_mm: pad_h,
                shape: PadShape::Rect,
                drill_mm: 0.0,
                net_name: Some(net1.into()),
            },
            SynthPinSpec {
                pin_number: "2".into(),
                local_x_mm: pitch * 0.5,
                local_y_mm: 0.0,
                width_mm: pad_w,
                height_mm: pad_h,
                shape: PadShape::Rect,
                drill_mm: 0.0,
                net_name: Some(net2.into()),
            },
        ],
    }
}

/// Shorthand for a 0402 resistor or capacitor (`1.0 × 0.5 mm`, 0.9 mm pad pitch).
#[allow(clippy::too_many_arguments)]
fn smd_0402(
    refdes: &str,
    val: &str,
    dev: &str,
    side: BoardSide,
    x: f64,
    y: f64,
    rot: f64,
    n1: &str,
    n2: &str,
) -> SynthComponentSpec {
    let fp = if refdes.starts_with('C') { "C0402" } else { "R0402" };
    smd_2pin(refdes, val, dev, fp, side, x, y, rot, 1.4, 0.7, 0.9, 0.5, 0.55, n1, n2)
}

/// Shorthand for a 0603 SMD component.
#[allow(clippy::too_many_arguments)]
fn smd_0603(
    refdes: &str,
    val: &str,
    dev: &str,
    side: BoardSide,
    x: f64,
    y: f64,
    rot: f64,
    n1: &str,
    n2: &str,
) -> SynthComponentSpec {
    let fp = if refdes.starts_with('C') { "C0603" } else { "R0603" };
    smd_2pin(refdes, val, dev, fp, side, x, y, rot, 2.2, 1.1, 1.5, 0.75, 0.85, n1, n2)
}

/// Shorthand for a 1206 SMD component (bulk cap / 0-ohm isolation jumper).
#[allow(clippy::too_many_arguments)]
fn smd_1206(
    refdes: &str,
    val: &str,
    dev: &str,
    side: BoardSide,
    x: f64,
    y: f64,
    rot: f64,
    n1: &str,
    n2: &str,
) -> SynthComponentSpec {
    let fp = if refdes.starts_with('C') {
        "C1206"
    } else if refdes.starts_with("JP") {
        "JP1206"
    } else {
        "R1206"
    };
    smd_2pin(refdes, val, dev, fp, side, x, y, rot, 3.8, 1.9, 2.8, 1.1, 1.6, n1, n2)
}

/// Shorthand for a 2512 power shunt / current-sense resistor.
#[allow(clippy::too_many_arguments)]
fn smd_2512_shunt(
    refdes: &str,
    val: &str,
    dev: &str,
    x: f64,
    y: f64,
    rot: f64,
    n1: &str,
    n2: &str,
) -> SynthComponentSpec {
    smd_2pin(
        refdes,
        val,
        dev,
        "R2512_SHUNT",
        BoardSide::Top,
        x,
        y,
        rot,
        7.0,
        3.5,
        5.4,
        1.8,
        3.1,
        n1,
        n2,
    )
}

/// Builds a PowerPAK SO-8 synchronous MOSFET (Pins 1-3 Source, Pin 4 Gate, Pins 5-8 Drain).
fn powerpak_mosfet(
    refdes: &str,
    part_value: &str,
    x: f64,
    y: f64,
    rot: f64,
    drain_net: &str,
    gate_net: &str,
    source_net: &str,
) -> SynthComponentSpec {
    let mut pins = Vec::new();
    for i in 0..4 {
        let py = -1.905 + (i as f64) * 1.27;
        let net = if i == 3 { gate_net } else { source_net };
        pins.push(SynthPinSpec {
            pin_number: format!("{}", i + 1),
            local_x_mm: -2.5,
            local_y_mm: py,
            width_mm: 1.1,
            height_mm: 0.65,
            shape: PadShape::Rect,
            drill_mm: 0.0,
            net_name: Some(net.into()),
        });
    }
    for i in 0..4 {
        let py = 1.905 - (i as f64) * 1.27;
        pins.push(SynthPinSpec {
            pin_number: format!("{}", i + 5),
            local_x_mm: 2.5,
            local_y_mm: py,
            width_mm: 1.2,
            height_mm: 0.75,
            shape: PadShape::Rect,
            drill_mm: 0.0,
            net_name: Some(drain_net.into()),
        });
    }
    SynthComponentSpec {
        refdes: refdes.into(),
        part_value: part_value.into(),
        device_name: format!("MOSFET_N_{part_value}_POWERPAK_SO8"),
        footprint: "POWERPAK-SO8".into(),
        side: BoardSide::Top,
        x_mm: x,
        y_mm: y,
        rotation_deg: rot,
        body_w_mm: 6.2,
        body_h_mm: 5.2,
        pins,
    }
}

/// Builds a QFN / LQFP perimeter-pad IC package with optional exposed thermal ground pad.
#[allow(clippy::too_many_arguments)]
fn qfn_ic(
    refdes: &str,
    part_value: &str,
    device_name: &str,
    footprint: &str,
    x: f64,
    y: f64,
    body_size: f64,
    pins_per_side: usize,
    pitch: f64,
    pin_nets: &[&str],
    has_ep_gnd: bool,
) -> SynthComponentSpec {
    let mut pins = Vec::new();
    let half_span = ((pins_per_side.saturating_sub(1)) as f64) * pitch * 0.5;
    let edge = body_size * 0.5;
    let pad_l = (pitch * 1.2).clamp(0.45, 0.9);
    let pad_w = (pitch * 0.55).clamp(0.22, 0.42);

    let total = pins_per_side * 4;
    for idx in 0..total {
        let side_idx = idx / pins_per_side;
        let pos = (idx % pins_per_side) as f64;
        let (lx, ly, pw, ph) = match side_idx {
            // Left edge: top to bottom (Pin 1 at top-left)
            0 => (-edge, half_span - pos * pitch, pad_l, pad_w),
            // Bottom edge: left to right
            1 => (-half_span + pos * pitch, -edge, pad_w, pad_l),
            // Right edge: bottom to top
            2 => (edge, -half_span + pos * pitch, pad_l, pad_w),
            // Top edge: right to left
            _ => (half_span - pos * pitch, edge, pad_w, pad_l),
        };
        let net = pin_nets
            .get(idx)
            .copied()
            .filter(|n| !n.is_empty() && *n != "NC")
            .map(String::from);
        pins.push(SynthPinSpec {
            pin_number: format!("{}", idx + 1),
            local_x_mm: lx,
            local_y_mm: ly,
            width_mm: pw,
            height_mm: ph,
            shape: PadShape::Rect,
            drill_mm: 0.0,
            net_name: net,
        });
    }

    if has_ep_gnd {
        let ep = (body_size * 0.48).max(1.5);
        pins.push(SynthPinSpec {
            pin_number: "EP".into(),
            local_x_mm: 0.0,
            local_y_mm: 0.0,
            width_mm: ep,
            height_mm: ep,
            shape: PadShape::Rect,
            drill_mm: 0.0,
            net_name: Some("GND".into()),
        });
    }

    SynthComponentSpec {
        refdes: refdes.into(),
        part_value: part_value.into(),
        device_name: device_name.into(),
        footprint: footprint.into(),
        side: BoardSide::Top,
        x_mm: x,
        y_mm: y,
        rotation_deg: 0.0,
        body_w_mm: body_size + 0.6,
        body_h_mm: body_size + 0.6,
        pins,
    }
}

/// Builds a through-hole single-row pin header (`2.54 mm` pitch).
fn pin_header_1x(
    refdes: &str,
    part_value: &str,
    device_name: &str,
    x: f64,
    y: f64,
    rot: f64,
    nets: &[&str],
) -> SynthComponentSpec {
    let n = nets.len();
    let pitch = 2.54;
    let half = ((n.saturating_sub(1)) as f64) * pitch * 0.5;
    let pins = nets
        .iter()
        .enumerate()
        .map(|(i, &net)| SynthPinSpec {
            pin_number: format!("{}", i + 1),
            local_x_mm: -half + (i as f64) * pitch,
            local_y_mm: 0.0,
            width_mm: 1.75,
            height_mm: 1.75,
            shape: if i == 0 { PadShape::Rect } else { PadShape::Circle },
            drill_mm: 1.0,
            net_name: Some(net.into()),
        })
        .collect();

    SynthComponentSpec {
        refdes: refdes.into(),
        part_value: part_value.into(),
        device_name: device_name.into(),
        footprint: format!("HDR_1X{n}_2.54MM"),
        side: BoardSide::Top,
        x_mm: x,
        y_mm: y,
        rotation_deg: rot,
        body_w_mm: (n as f64) * pitch + 0.6,
        body_h_mm: 2.8,
        pins,
    }
}

/// Builds the complete **E.I.S.L.E.R. Atlas-M1 Rev 1.0** motherboard blueprint.
fn build_atlas_m1() -> SyntheticBoardSpec {
    let mut components: Vec<SynthComponentSpec> = Vec::new();
    let mut vias: Vec<SynthViaSpec> = Vec::new();
    let mut tracks: Vec<SynthTrackSpec> = Vec::new();
    let mut pours: Vec<SynthPourSpec> = Vec::new();
    let mut texts: Vec<SynthTextSpec> = Vec::new();

    // ------------------------------------------------------------------
    // 1. Mini-ITX Mechanical Mounting Holes (H1..H4 -> GND)
    // ------------------------------------------------------------------
    for (idx, &(hx, hy)) in [(10.0, 10.0), (160.0, 10.0), (160.0, 160.0), (10.0, 160.0)]
        .iter()
        .enumerate()
    {
        components.push(SynthComponentSpec {
            refdes: format!("H{}", idx + 1),
            part_value: "MTG_M3_PLATED".into(),
            device_name: "MOUNTING_HOLE_3.2MM_GND".into(),
            footprint: "MH_6.4MM_D3.2MM".into(),
            side: BoardSide::Top,
            x_mm: hx,
            y_mm: hy,
            rotation_deg: 0.0,
            body_w_mm: 6.4,
            body_h_mm: 6.4,
            pins: vec![SynthPinSpec {
                pin_number: "1".into(),
                local_x_mm: 0.0,
                local_y_mm: 0.0,
                width_mm: 6.2,
                height_mm: 6.2,
                shape: PadShape::Circle,
                drill_mm: 3.2,
                net_name: Some("GND".into()),
            }],
        });
    }

    // ------------------------------------------------------------------
    // 2. Stage 1 — 19V DC Input, Fuse, TVS, Reverse-Polarity FET & Shunt
    // ------------------------------------------------------------------
    // J1: Molex 39-01-2040 4-pin Mini-Fit Jr DC-IN (19V)
    components.push(SynthComponentSpec {
        refdes: "J1".into(),
        part_value: "Molex 39-01-2040 (19V DC-IN)".into(),
        device_name: "CONN_MINIFIT_JR_2X2_19V".into(),
        footprint: "MOLEX_39-01-2040".into(),
        side: BoardSide::Top,
        x_mm: 16.0,
        y_mm: 34.0,
        rotation_deg: 0.0,
        body_w_mm: 9.6,
        body_h_mm: 10.0,
        pins: vec![
            SynthPinSpec { pin_number: "1".into(), local_x_mm: -2.1, local_y_mm: 2.1, width_mm: 2.4, height_mm: 2.4, shape: PadShape::Rect, drill_mm: 1.4, net_name: Some("DC_IN_19V".into()) },
            SynthPinSpec { pin_number: "2".into(), local_x_mm: 2.1, local_y_mm: 2.1, width_mm: 2.4, height_mm: 2.4, shape: PadShape::Circle, drill_mm: 1.4, net_name: Some("DC_IN_19V".into()) },
            SynthPinSpec { pin_number: "3".into(), local_x_mm: -2.1, local_y_mm: -2.1, width_mm: 2.4, height_mm: 2.4, shape: PadShape::Circle, drill_mm: 1.4, net_name: Some("GND".into()) },
            SynthPinSpec { pin_number: "4".into(), local_x_mm: 2.1, local_y_mm: -2.1, width_mm: 2.4, height_mm: 2.4, shape: PadShape::Circle, drill_mm: 1.4, net_name: Some("GND".into()) },
        ],
    });
    // F1: Littelfuse 0451010 10A SMD Fuse
    components.push(smd_2pin(
        "F1", "10A 125V (0451010)", "FUSE_10A_NANO2", "FUSE_2410",
        BoardSide::Top, 27.0, 36.0, 0.0, 6.2, 2.8, 5.0, 1.8, 2.6, "DC_IN_19V", "VIN_FUSED",
    ));
    // D1: Littelfuse SMBJ20A 20V TVS Diode
    components.push(smd_2pin(
        "D1", "SMBJ20A (20V TVS)", "DIODE_TVS_SMBJ20A", "DO-214AA_SMB",
        BoardSide::Top, 27.0, 29.0, 0.0, 5.4, 3.8, 4.2, 1.6, 2.3, "VIN_FUSED", "GND",
    ));
    // Q1: Infineon BSC014N04LS Input Protection MOSFET
    components.push(powerpak_mosfet(
        "Q1", "BSC014N04LS", 36.0, 36.0, 0.0, "VIN_FUSED", "CHG_ACDRV", "VIN_PROT",
    ));
    components.push(smd_0402("R1", "100k", "RES_0402_100K", BoardSide::Top, 36.0, 29.5, 0.0, "VIN_FUSED", "CHG_ACDRV"));
    components.push(smd_0402("R2", "47k", "RES_0402_47K", BoardSide::Top, 39.5, 29.5, 0.0, "CHG_ACDRV", "GND"));
    // R3: Vishay WSL2512 10mOhm Current-Sense Shunt
    components.push(smd_2512_shunt(
        "R3", "10mOhm 1% 1W (WSL2512)", "RES_SHUNT_10MOHM_2512", 46.5, 36.0, 0.0, "VIN_PROT", "VIN_19V",
    ));
    // Kelvin sense series resistors to EC ADC
    components.push(smd_0402("R4", "10R", "RES_0402_10R", BoardSide::Top, 45.0, 31.5, 0.0, "VIN_PROT", "ISENSE_P"));
    components.push(smd_0402("R5", "10R", "RES_0402_10R", BoardSide::Top, 48.0, 31.5, 0.0, "VIN_19V", "ISENSE_N"));
    // Input bulk ceramic capacitors
    components.push(smd_1206("C1", "10uF 35V X5R", "CAP_1206_10UF_35V", BoardSide::Top, 54.0, 38.0, 90.0, "VIN_19V", "GND"));
    components.push(smd_1206("C2", "10uF 35V X5R", "CAP_1206_10UF_35V", BoardSide::Top, 57.0, 38.0, 90.0, "VIN_19V", "GND"));
    components.push(smd_0603("C3", "100nF 50V X7R", "CAP_0603_100NF_50V", BoardSide::Top, 54.0, 32.0, 0.0, "VIN_19V", "GND"));

    // ------------------------------------------------------------------
    // 3. Stage 2 — Dual Always-On Buck Regulator (+5V_ALW & +3V3_ALW)
    //    U1: Texas Instruments TPS51225CRUKR (QFN-20)
    // ------------------------------------------------------------------
    let u1_nets = [
        "CS1_5V", "VFB_5V", "+3V3_LDO", "GND", "VFB_3V3",
        "EN2_3V3", "PGOOD_3V5V", "VBST_3V3", "DRVH_3V3", "SW_3V3",
        "DRVL_3V3", "VIN_19V", "+5V_LDO", "GND", "DRVL_5V",
        "SW_5V", "DRVH_5V", "VBST_5V", "CS2_3V3", "EN1_5V",
    ];
    components.push(qfn_ic(
        "U1", "TPS51225C", "TI_TPS51225CRUKR_QFN20", "QFN-20_3X3MM",
        24.0, 78.0, 3.8, 5, 0.65, &u1_nets, true,
    ));
    components.push(smd_0603("C4", "2.2uF 10V", "CAP_0603_2.2UF", BoardSide::Top, 17.5, 78.0, 90.0, "+3V3_LDO", "GND"));
    components.push(smd_0603("C5", "4.7uF 10V", "CAP_0603_4.7UF", BoardSide::Top, 17.5, 82.0, 90.0, "+5V_LDO", "GND"));
    components.push(smd_0402("R6", "100k", "RES_0402_100K", BoardSide::Top, 17.5, 74.0, 0.0, "VIN_19V", "EN1_5V"));
    components.push(smd_0402("R7", "100k", "RES_0402_100K", BoardSide::Top, 17.5, 71.5, 0.0, "VIN_19V", "EN2_3V3"));
    components.push(smd_0402("R8", "10k", "RES_0402_10K", BoardSide::Top, 24.0, 71.5, 0.0, "+3V3_ALW", "PGOOD_3V5V"));

    // 5V_ALW Buck Phase (North of U1)
    components.push(powerpak_mosfet("Q2", "SiRA14DP", 34.0, 92.0, 0.0, "VIN_19V", "DRVH_5V", "SW_5V"));
    components.push(powerpak_mosfet("Q3", "SiRA14DP", 34.0, 84.0, 0.0, "SW_5V", "DRVL_5V", "GND"));
    components.push(smd_0402("C6", "100nF 25V", "CAP_0402_100NF", BoardSide::Top, 28.5, 87.0, 0.0, "VBST_5V", "SW_5V"));
    components.push(smd_2pin(
        "L1", "2.2uH 11A (SRP6540)", "IND_PWR_2R2_SRP6540", "IND_SRP6540",
        BoardSide::Top, 45.0, 88.0, 0.0, 6.8, 6.5, 5.4, 2.0, 3.2, "SW_5V", "+5V_ALW_RAW",
    ));
    // TPS51225C Vref = 2.0V -> 2.0 * (1 + 15.0k / 10.0k) = 5.00V
    components.push(smd_0402("R9", "15.0k 1%", "RES_0402_15K_1PCT", BoardSide::Top, 30.0, 98.0, 0.0, "+5V_ALW_RAW", "VFB_5V"));
    components.push(smd_0402("R10", "10.0k 1%", "RES_0402_10K_1PCT", BoardSide::Top, 30.0, 96.0, 0.0, "VFB_5V", "GND"));
    components.push(smd_2pin(
        "C7", "220uF 10V Polymer", "CAP_POLY_220UF_10V_D", "CASE_D_7343",
        BoardSide::Top, 54.0, 88.0, 90.0, 7.3, 4.3, 5.8, 1.8, 2.6, "+5V_ALW_RAW", "GND",
    ));
    components.push(smd_0603("C8", "22uF 10V X5R", "CAP_0805_22UF", BoardSide::Top, 59.0, 88.0, 90.0, "+5V_ALW_RAW", "GND"));
    components.push(smd_1206("JP1", "0R Jumper (5V_ALW)", "JUMPER_0OHM_1206", BoardSide::Top, 54.0, 95.0, 0.0, "+5V_ALW_RAW", "+5V_ALW"));

    // 3.3V_ALW Buck Phase (South of U1)
    components.push(powerpak_mosfet("Q4", "SiRA14DP", 34.0, 68.0, 0.0, "VIN_19V", "DRVH_3V3", "SW_3V3"));
    components.push(powerpak_mosfet("Q5", "SiRA14DP", 34.0, 60.0, 0.0, "SW_3V3", "DRVL_3V3", "GND"));
    components.push(smd_0402("C9", "100nF 25V", "CAP_0402_100NF", BoardSide::Top, 28.5, 65.0, 0.0, "VBST_3V3", "SW_3V3"));
    components.push(smd_2pin(
        "L2", "3.3uH 9.5A (SRP6540)", "IND_PWR_3R3_SRP6540", "IND_SRP6540",
        BoardSide::Top, 45.0, 64.0, 0.0, 6.8, 6.5, 5.4, 2.0, 3.2, "SW_3V3", "+3V3_ALW_RAW",
    ));
    // TPS51225C Vref = 2.0V -> 2.0 * (1 + 6.49k / 10.0k) = 3.298V
    components.push(smd_0402("R11", "6.49k 1%", "RES_0402_6K49_1PCT", BoardSide::Top, 30.0, 53.5, 0.0, "+3V3_ALW_RAW", "VFB_3V3"));
    components.push(smd_0402("R12", "10.0k 1%", "RES_0402_10K_1PCT", BoardSide::Top, 30.0, 51.5, 0.0, "VFB_3V3", "GND"));
    components.push(smd_2pin(
        "C10", "220uF 6.3V Polymer", "CAP_POLY_220UF_6V3_D", "CASE_D_7343",
        BoardSide::Top, 54.0, 64.0, 90.0, 7.3, 4.3, 5.8, 1.8, 2.6, "+3V3_ALW_RAW", "GND",
    ));
    components.push(smd_0603("C11", "22uF 10V X5R", "CAP_0805_22UF", BoardSide::Top, 59.0, 64.0, 90.0, "+3V3_ALW_RAW", "GND"));
    components.push(smd_1206("JP2", "0R Jumper (3V3_ALW)", "JUMPER_0OHM_1206", BoardSide::Top, 54.0, 57.0, 0.0, "+3V3_ALW_RAW", "+3V3_ALW"));

    // ------------------------------------------------------------------
    // 4. Stage 3 — Core Buck (+1V05_CORE) & DDR4 Power (+1V2_VDDQ / +0V6_VTT)
    // ------------------------------------------------------------------
    // U2: TI TPS53355 30A Sync Buck (1.05V Core)
    let u2_nets = [
        "VIN_19V", "VIN_19V", "VIN_19V", "GND", "GND",
        "SW_CORE", "SW_CORE", "SW_CORE", "VBST_CORE", "VFB_CORE",
        "PGOOD_CORE", "EN_1V05_CORE", "+5V_ALW", "GND", "GND",
        "GND", "SW_CORE", "SW_CORE", "VIN_19V", "VIN_19V",
    ];
    components.push(qfn_ic(
        "U2", "TPS53355", "TI_TPS53355DQPR_SON20", "SON-20_5X6MM",
        24.0, 118.0, 5.2, 5, 0.85, &u2_nets, true,
    ));
    components.push(smd_1206("C12", "10uF 25V X5R", "CAP_1206_10UF_25V", BoardSide::Top, 16.0, 118.0, 90.0, "VIN_19V", "GND"));
    components.push(smd_1206("C13", "10uF 25V X5R", "CAP_1206_10UF_25V", BoardSide::Top, 19.0, 118.0, 90.0, "VIN_19V", "GND"));
    components.push(smd_0402("C14", "100nF 25V", "CAP_0402_100NF", BoardSide::Top, 24.0, 112.0, 0.0, "VBST_CORE", "SW_CORE"));
    components.push(smd_2pin(
        "L3", "0.68uH 22A (744325068)", "IND_PWR_0R68_WE744325", "IND_10X10MM",
        BoardSide::Top, 36.0, 118.0, 0.0, 10.2, 10.2, 8.2, 2.5, 4.0, "SW_CORE", "+1V05_CORE_RAW",
    ));
    components.push(smd_2512_shunt(
        "R13", "5mOhm 1% 1W (WSL2512)", "RES_SHUNT_5MOHM_2512", 48.0, 118.0, 0.0, "+1V05_CORE_RAW", "+1V05_CORE",
    ));
    // TPS53355 Vref = 0.6V -> 0.6 * (1 + 7.5k / 10.0k) = 1.05V
    components.push(smd_0402("R14", "7.50k 1%", "RES_0402_7K5_1PCT", BoardSide::Top, 29.0, 111.5, 0.0, "+1V05_CORE", "VFB_CORE"));
    components.push(smd_0402("R15", "10.0k 1%", "RES_0402_10K_1PCT", BoardSide::Top, 32.5, 111.5, 0.0, "VFB_CORE", "GND"));
    components.push(smd_2pin(
        "C15", "330uF 2.5V Polymer", "CAP_POLY_330UF_2V5", "CASE_D_7343",
        BoardSide::Top, 56.5, 118.0, 90.0, 7.3, 4.3, 5.8, 1.8, 2.6, "+1V05_CORE", "GND",
    ));
    components.push(smd_2pin(
        "C16", "330uF 2.5V Polymer", "CAP_POLY_330UF_2V5", "CASE_D_7343",
        BoardSide::Top, 62.0, 118.0, 90.0, 7.3, 4.3, 5.8, 1.8, 2.6, "+1V05_CORE", "GND",
    ));

    // U3: MPS MPQ8636 20A Sync Buck (1.2V DDR4 VDDQ)
    let u3_nets = [
        "VIN_19V", "VIN_19V", "GND", "GND",
        "SW_DDR", "SW_DDR", "VBST_DDR", "VFB_DDR",
        "PGOOD_DDR", "EN_1V2_DDR", "+5V_ALW", "GND",
        "GND", "SW_DDR", "VIN_19V", "VIN_19V",
    ];
    components.push(qfn_ic(
        "U3", "MPQ8636", "MPS_MPQ8636GLE_QFN16", "QFN-16_4X4MM",
        24.0, 142.0, 4.2, 4, 0.85, &u3_nets, true,
    ));
    components.push(smd_1206("C17", "10uF 25V X5R", "CAP_1206_10UF_25V", BoardSide::Top, 16.5, 142.0, 90.0, "VIN_19V", "GND"));
    components.push(smd_0402("C18", "100nF 25V", "CAP_0402_100NF", BoardSide::Top, 24.0, 136.5, 0.0, "VBST_DDR", "SW_DDR"));
    components.push(smd_2pin(
        "L4", "1.0uH 15A (SRP6540)", "IND_PWR_1R0_SRP6540", "IND_SRP6540",
        BoardSide::Top, 35.0, 142.0, 0.0, 6.8, 6.5, 5.4, 2.0, 3.2, "SW_DDR", "+1V2_VDDQ_RAW",
    ));
    // MPQ8636 Vref = 0.6V -> 0.6 * (1 + 10.0k / 10.0k) = 1.20V
    components.push(smd_0402("R16", "10.0k 1%", "RES_0402_10K_1PCT", BoardSide::Top, 29.0, 136.5, 0.0, "+1V2_VDDQ_RAW", "VFB_DDR"));
    components.push(smd_0402("R17", "10.0k 1%", "RES_0402_10K_1PCT", BoardSide::Top, 32.5, 136.5, 0.0, "VFB_DDR", "GND"));
    components.push(smd_1206("JP3", "0R Jumper (1V2_VDDQ)", "JUMPER_0OHM_1206", BoardSide::Top, 44.0, 142.0, 0.0, "+1V2_VDDQ_RAW", "+1V2_VDDQ"));
    components.push(smd_2pin(
        "C19", "220uF 6.3V Polymer", "CAP_POLY_220UF_6V3_D", "CASE_D_7343",
        BoardSide::Top, 51.0, 142.0, 90.0, 7.3, 4.3, 5.8, 1.8, 2.6, "+1V2_VDDQ", "GND",
    ));

    // U4: TI TPS51200 DDR VTT Sink/Source Terminator (+0V6_VTT)
    let u4_nets = [
        "DDR_VREF", "+1V2_VDDQ", "+0V6_VTT", "GND",
        "+0V6_VTT", "DDR_VREF", "EN_1V2_DDR", "GND",
        "PGOOD_DDR", "+3V3_ALW", "GND", "NC",
    ];
    components.push(qfn_ic(
        "U4", "TPS51200", "TI_TPS51200DRCR_VSON10", "VSON-10_3X3MM",
        60.0, 142.0, 3.2, 3, 0.75, &u4_nets, true,
    ));
    components.push(smd_0402("R18", "10.0k 1%", "RES_0402_10K_1PCT", BoardSide::Top, 58.0, 136.5, 0.0, "+1V2_VDDQ", "DDR_VREF"));
    components.push(smd_0402("R19", "10.0k 1%", "RES_0402_10K_1PCT", BoardSide::Top, 61.5, 136.5, 0.0, "DDR_VREF", "GND"));
    components.push(smd_0603("C20", "10uF 6.3V X5R", "CAP_0603_10UF", BoardSide::Top, 65.5, 142.0, 90.0, "+0V6_VTT", "GND"));

    // Q6: +3V3_ALW -> +3V3_MAIN Load Switch (TPS22975 / Si2301 stage)
    components.push(powerpak_mosfet("Q6", "SiRA14DP (3V3_MAIN SW)", 64.0, 74.0, 0.0, "+3V3_ALW", "EN_3V3_MAIN", "+3V3_MAIN"));
    components.push(smd_0603("C21", "10uF 10V X5R", "CAP_0603_10UF", BoardSide::Top, 64.0, 67.5, 0.0, "+3V3_MAIN", "GND"));

    // ------------------------------------------------------------------
    // 5. Stage 4 — Embedded Controller & Power Sequencer (STM32G071RBT6)
    // ------------------------------------------------------------------
    let u5_nets = [
        "+3V3_ALW", "GND", "EC_OSC_IN", "EC_OSC_OUT", "EC_NRST", "ISENSE_P", "ISENSE_N", "PGOOD_3V5V",
        "PGOOD_DDR", "PGOOD_CORE", "PWR_BTN_N", "EN_1V2_DDR", "EN_1V05_CORE", "EN_3V3_MAIN", "SYS_RESET_N", "GND",
        "+3V3_ALW", "I2C1_SCL", "I2C1_SDA", "FAN_PWM", "FAN_TACH", "SWDIO", "SWCLK", "GND",
        "+3V3_ALW", "UART1_TX", "UART1_RX", "EC_LED_STAT", "NC", "NC", "NC", "GND",
    ];
    components.push(qfn_ic(
        "U5", "STM32G071RBT6", "ST_STM32G071RBT6_EC", "LQFP-32_7X7MM",
        86.0, 40.0, 7.6, 8, 0.8, &u5_nets, false,
    ));
    // 8MHz Crystal Y1 + 18pF load caps
    components.push(smd_2pin(
        "Y1", "8.000MHz (ABM8)", "XTAL_8MHZ_ABM8", "XTAL_3225",
        BoardSide::Top, 74.0, 42.0, 0.0, 3.2, 2.5, 2.2, 1.0, 1.6, "EC_OSC_IN", "EC_OSC_OUT",
    ));
    components.push(smd_0402("C22", "18pF C0G", "CAP_0402_18PF_C0G", BoardSide::Top, 72.5, 38.5, 0.0, "EC_OSC_IN", "GND"));
    components.push(smd_0402("C23", "18pF C0G", "CAP_0402_18PF_C0G", BoardSide::Top, 75.5, 38.5, 0.0, "EC_OSC_OUT", "GND"));
    // EC decoupling (TOP + BOTTOM)
    components.push(smd_0402("C24", "100nF 16V", "CAP_0402_100NF", BoardSide::Top, 79.0, 45.0, 90.0, "+3V3_ALW", "GND"));
    components.push(smd_0402("C25", "100nF 16V", "CAP_0402_100NF", BoardSide::Bottom, 86.0, 40.0, 0.0, "+3V3_ALW", "GND"));
    components.push(smd_0402("C26", "100nF 16V", "CAP_0402_100NF", BoardSide::Bottom, 86.0, 43.0, 0.0, "+3V3_ALW", "GND"));
    // I2C1 4.7k pull-ups + Power Button pull-up + ESD diode
    components.push(smd_0402("R20", "4.7k", "RES_0402_4K7", BoardSide::Top, 94.0, 45.0, 0.0, "+3V3_ALW", "I2C1_SCL"));
    components.push(smd_0402("R21", "4.7k", "RES_0402_4K7", BoardSide::Top, 94.0, 43.0, 0.0, "+3V3_ALW", "I2C1_SDA"));
    components.push(smd_0402("R22", "10k", "RES_0402_10K", BoardSide::Top, 94.0, 38.0, 0.0, "+3V3_ALW", "PWR_BTN_N"));
    components.push(smd_0402("R23", "10k", "RES_0402_10K", BoardSide::Top, 79.0, 35.0, 0.0, "+3V3_ALW", "EC_NRST"));
    components.push(smd_0402("D2", "PESD5V0S1BL", "DIODE_ESD_PESD5V0", BoardSide::Top, 98.0, 34.0, 0.0, "PWR_BTN_N", "GND"));
    // SWD Header J2 & Power Button Header J3
    components.push(pin_header_1x("J2", "SWD Debug (5-Pin)", "HDR_SWD_5P", 76.0, 26.0, 0.0, &["+3V3_ALW", "SWDIO", "SWCLK", "EC_NRST", "GND"]));
    components.push(pin_header_1x("J3", "PWR_BTN Header", "HDR_PWRBTN_2P", 98.0, 26.0, 0.0, &["PWR_BTN_N", "GND"]));

    // ------------------------------------------------------------------
    // 6. Stage 5 — Main Application SoC: NXP i.MX8M Plus (MIMX8ML8DVNLZAB)
    //    10x10 BGA-100 Grid (1.0mm ball pitch) at Center (95, 92)
    // ------------------------------------------------------------------
    let rows = ["A", "B", "C", "D", "E", "F", "G", "H", "J", "K"];
    let mut u6_pins: Vec<SynthPinSpec> = Vec::with_capacity(100);
    let ddr_north = [
        "DDR4_DQ0", "DDR4_DQ1", "DDR4_DQ2", "DDR4_DQ3", "DDR4_DQ4",
        "DDR4_DQ5", "DDR4_DQ6", "DDR4_DQ7", "DDR4_CK_P", "DDR4_CK_N",
        "DDR4_A0", "DDR4_A1", "DDR4_A2", "DDR4_A3", "DDR4_A4",
        "DDR4_A5", "DDR4_A6", "DDR4_A7", "DDR4_CS_N", "DDR4_WE_N",
    ];
    let eth_pcie_east = [
        "RGMII_TXD0", "RGMII_TXD1", "RGMII_TXD2", "RGMII_TXD3", "RGMII_TXC",
        "RGMII_RXD0", "RGMII_RXD1", "RGMII_RXD2", "RGMII_RXD3", "RGMII_RXC",
        "RGMII_MDC", "RGMII_MDIO", "PCIE_TX0_P", "PCIE_TX0_N", "PCIE_RX0_P",
        "PCIE_RX0_N", "PCIE_REFCLK_P", "PCIE_REFCLK_N",
    ];
    let qspi_west = [
        "QSPI_CS_N", "QSPI_CLK", "QSPI_D0", "QSPI_D1", "QSPI_D2",
        "QSPI_D3", "SYS_RESET_N", "I2C1_SCL", "I2C1_SDA", "SOC_OSC_IN",
        "SOC_OSC_OUT", "USB1_DP", "USB1_DM", "UART1_TX", "UART1_RX",
    ];

    for (ri, rname) in rows.iter().enumerate() {
        for ci in 0..10usize {
            let lx = -4.5 + (ci as f64) * 1.0;
            let ly = 4.5 - (ri as f64) * 1.0;
            let net: &str = if ri == 0 {
                ddr_north[ci]
            } else if ri == 1 {
                ddr_north[10 + ci]
            } else if ri >= 3 && ri <= 6 && ci >= 3 && ci <= 6 {
                // Core BGA power/ground center ball array
                match (ri + ci) % 4 {
                    0 => "+1V05_CORE",
                    1 => "GND",
                    2 => "+1V2_VDDQ",
                    _ => "GND",
                }
            } else if ci == 9 && ri >= 2 && ri <= 9 {
                eth_pcie_east[(ri - 2).min(eth_pcie_east.len() - 1)]
            } else if ci == 8 && ri >= 2 && ri <= 9 {
                eth_pcie_east[(8 + ri - 2).min(eth_pcie_east.len() - 1)]
            } else if ci == 0 && ri >= 2 && ri <= 9 {
                qspi_west[(ri - 2).min(qspi_west.len() - 1)]
            } else if ci == 1 && ri >= 2 && ri <= 8 {
                qspi_west[(8 + ri - 2).min(qspi_west.len() - 1)]
            } else if ri == 9 {
                match ci {
                    2 => "USB1_DP",
                    3 => "USB1_DM",
                    4 => "UART1_TX",
                    5 => "UART1_RX",
                    6 => "+3V3_MAIN",
                    7 => "+3V3_MAIN",
                    _ => "GND",
                }
            } else if (ri + ci) % 3 == 0 {
                "+3V3_MAIN"
            } else if (ri + ci) % 3 == 1 {
                "+1V05_CORE"
            } else {
                "GND"
            };
            u6_pins.push(SynthPinSpec {
                pin_number: format!("{rname}{}", ci + 1),
                local_x_mm: lx,
                local_y_mm: ly,
                width_mm: 0.45,
                height_mm: 0.45,
                shape: PadShape::Circle,
                drill_mm: 0.0,
                net_name: Some(net.into()),
            });
        }
    }
    components.push(SynthComponentSpec {
        refdes: "U6".into(),
        part_value: "MIMX8ML8DVNLZAB (i.MX8M Plus)".into(),
        device_name: "NXP_MIMX8ML8DVNLZAB_FCBGA".into(),
        footprint: "FCBGA-100_14X14MM".into(),
        side: BoardSide::Top,
        x_mm: 95.0,
        y_mm: 92.0,
        rotation_deg: 0.0,
        body_w_mm: 14.0,
        body_h_mm: 14.0,
        pins: u6_pins,
    });

    // 24MHz SoC Reference Crystal Y2 + 12pF load caps
    components.push(smd_2pin(
        "Y2", "24.000MHz (7M-24.000)", "XTAL_24MHZ_TXC7M", "XTAL_3225",
        BoardSide::Top, 83.0, 82.0, 0.0, 3.2, 2.5, 2.2, 1.0, 1.6, "SOC_OSC_IN", "SOC_OSC_OUT",
    ));
    components.push(smd_0402("C27", "12pF C0G", "CAP_0402_12PF_C0G", BoardSide::Top, 81.5, 78.5, 0.0, "SOC_OSC_IN", "GND"));
    components.push(smd_0402("C28", "12pF C0G", "CAP_0402_12PF_C0G", BoardSide::Top, 84.5, 78.5, 0.0, "SOC_OSC_OUT", "GND"));

    // 12x BOTTOM-side Under-BGA Decoupling Capacitors (C30..C41) directly under U6!
    let bga_decouple_rails = [
        "+1V05_CORE", "+1V05_CORE", "+1V05_CORE", "+1V05_CORE",
        "+1V2_VDDQ", "+1V2_VDDQ", "+1V2_VDDQ", "+1V2_VDDQ",
        "+3V3_MAIN", "+3V3_MAIN", "+1V05_CORE", "+1V05_CORE",
    ];
    for (i, &rail) in bga_decouple_rails.iter().enumerate() {
        let col = (i % 4) as f64;
        let row = (i / 4) as f64;
        let cx = 91.5 + col * 2.3;
        let cy = 89.0 + row * 3.0;
        components.push(smd_0402(
            &format!("C{}", 30 + i),
            "100nF 10V X5R",
            "CAP_0402_100NF_BGA",
            BoardSide::Bottom,
            cx,
            cy,
            0.0,
            rail,
            "GND",
        ));
    }

    // ------------------------------------------------------------------
    // 7. Stage 6 — DDR4 SDRAM IC: Micron MT40A512M16LY-062E (FBGA-48)
    // ------------------------------------------------------------------
    let ddr_rows = ["A", "B", "C", "D", "E", "F"];
    let mut u7_pins = Vec::with_capacity(48);
    let ddr_sigs = [
        "DDR4_DQ0", "DDR4_DQ1", "DDR4_DQ2", "DDR4_DQ3", "DDR4_DQ4", "DDR4_DQ5", "DDR4_DQ6", "DDR4_DQ7",
        "DDR4_A0", "DDR4_A1", "DDR4_A2", "DDR4_A3", "DDR4_A4", "DDR4_A5", "DDR4_A6", "DDR4_A7",
        "DDR4_CK_P", "DDR4_CK_N", "DDR4_CS_N", "DDR4_WE_N", "DDR4_ZQ", "DDR_VREF", "+0V6_VTT", "GND",
    ];
    for (ri, rname) in ddr_rows.iter().enumerate() {
        for ci in 0..8usize {
            let lx = -4.2 + (ci as f64) * 1.2;
            let ly = 2.5 - (ri as f64) * 1.0;
            let net = if ri < 3 {
                ddr_sigs[ri * 8 + ci]
            } else if ri == 3 {
                if ci % 2 == 0 { "+1V2_VDDQ" } else { "GND" }
            } else if ri == 4 {
                if ci % 2 == 0 { "+0V6_VTT" } else { "+1V2_VDDQ" }
            } else {
                "GND"
            };
            u7_pins.push(SynthPinSpec {
                pin_number: format!("{rname}{}", ci + 1),
                local_x_mm: lx,
                local_y_mm: ly,
                width_mm: 0.45,
                height_mm: 0.45,
                shape: PadShape::Circle,
                drill_mm: 0.0,
                net_name: Some(net.into()),
            });
        }
    }
    components.push(SynthComponentSpec {
        refdes: "U7".into(),
        part_value: "MT40A512M16LY-062E (8Gb DDR4)".into(),
        device_name: "MICRON_MT40A512M16LY_FBGA".into(),
        footprint: "FBGA-48_12X8MM".into(),
        side: BoardSide::Top,
        x_mm: 95.0,
        y_mm: 132.0,
        rotation_deg: 0.0,
        body_w_mm: 12.0,
        body_h_mm: 8.2,
        pins: u7_pins,
    });
    // Real JEDEC DDR4 ZQ 240 Ohm 1% calibration resistor & 100 Ohm differential clock termination!
    components.push(smd_0402("R30", "240R 1% (ZQ Cal)", "RES_0402_240R_1PCT", BoardSide::Top, 104.5, 132.0, 0.0, "DDR4_ZQ", "GND"));
    components.push(smd_0402("R31", "100R 1% (CK Term)", "RES_0402_100R_1PCT", BoardSide::Top, 95.0, 124.5, 0.0, "DDR4_CK_P", "DDR4_CK_N"));
    // DDR4 decoupling caps (BOTTOM directly beneath U7 + TOP bulk)
    for i in 0..4 {
        components.push(smd_0402(
            &format!("C{}", 42 + i),
            "100nF 10V X5R",
            "CAP_0402_100NF_DDR",
            BoardSide::Bottom,
            90.5 + (i as f64) * 3.0,
            132.0,
            90.0,
            if i < 2 { "+1V2_VDDQ" } else { "+0V6_VTT" },
            "GND",
        ));
    }
    components.push(smd_0603("C46", "10uF 6.3V X5R", "CAP_0603_10UF", BoardSide::Top, 85.0, 132.0, 90.0, "+1V2_VDDQ", "GND"));

    // ------------------------------------------------------------------
    // 8. Stage 7 — QSPI NOR Boot Flash: Winbond W25Q128JVSIQ (SOIC-8)
    // ------------------------------------------------------------------
    components.push(SynthComponentSpec {
        refdes: "U8".into(),
        part_value: "W25Q128JVSIQ (128Mb QSPI)".into(),
        device_name: "WINBOND_W25Q128JVSIQ_SOIC8".into(),
        footprint: "SOIC-8_3.9X4.9MM".into(),
        side: BoardSide::Top,
        x_mm: 76.0,
        y_mm: 94.0,
        rotation_deg: 0.0,
        body_w_mm: 6.2,
        body_h_mm: 5.2,
        pins: vec![
            SynthPinSpec { pin_number: "1".into(), local_x_mm: -2.6, local_y_mm: 1.905, width_mm: 1.2, height_mm: 0.6, shape: PadShape::Rect, drill_mm: 0.0, net_name: Some("QSPI_CS_N".into()) },
            SynthPinSpec { pin_number: "2".into(), local_x_mm: -2.6, local_y_mm: 0.635, width_mm: 1.2, height_mm: 0.6, shape: PadShape::Rect, drill_mm: 0.0, net_name: Some("QSPI_D1".into()) },
            SynthPinSpec { pin_number: "3".into(), local_x_mm: -2.6, local_y_mm: -0.635, width_mm: 1.2, height_mm: 0.6, shape: PadShape::Rect, drill_mm: 0.0, net_name: Some("QSPI_D2".into()) },
            SynthPinSpec { pin_number: "4".into(), local_x_mm: -2.6, local_y_mm: -1.905, width_mm: 1.2, height_mm: 0.6, shape: PadShape::Rect, drill_mm: 0.0, net_name: Some("GND".into()) },
            SynthPinSpec { pin_number: "5".into(), local_x_mm: 2.6, local_y_mm: -1.905, width_mm: 1.2, height_mm: 0.6, shape: PadShape::Rect, drill_mm: 0.0, net_name: Some("QSPI_D0".into()) },
            SynthPinSpec { pin_number: "6".into(), local_x_mm: 2.6, local_y_mm: -0.635, width_mm: 1.2, height_mm: 0.6, shape: PadShape::Rect, drill_mm: 0.0, net_name: Some("QSPI_CLK".into()) },
            SynthPinSpec { pin_number: "7".into(), local_x_mm: 2.6, local_y_mm: 0.635, width_mm: 1.2, height_mm: 0.6, shape: PadShape::Rect, drill_mm: 0.0, net_name: Some("QSPI_D3".into()) },
            SynthPinSpec { pin_number: "8".into(), local_x_mm: 2.6, local_y_mm: 1.905, width_mm: 1.2, height_mm: 0.6, shape: PadShape::Rect, drill_mm: 0.0, net_name: Some("+3V3_MAIN".into()) },
        ],
    });
    components.push(smd_0402("R35", "10k", "RES_0402_10K", BoardSide::Top, 76.0, 99.5, 0.0, "+3V3_MAIN", "QSPI_CS_N"));
    components.push(smd_0402("C47", "100nF 16V", "CAP_0402_100NF", BoardSide::Top, 80.5, 97.5, 0.0, "+3V3_MAIN", "GND"));

    // ------------------------------------------------------------------
    // 9. Stage 8 — Gigabit Ethernet PHY (RTL8211FI-CG) & RJ45 MagJack (J4)
    // ------------------------------------------------------------------
    let u9_nets = [
        "MDI0_P", "MDI0_N", "MDI1_P", "MDI1_N", "MDI2_P", "MDI2_N", "MDI3_P", "MDI3_N",
        "+3V3_MAIN", "ETH_RSET", "ETH_XTAL_IN", "ETH_XTAL_OUT", "GND", "ETH_LED_LINK", "ETH_LED_ACT", "SYS_RESET_N",
        "RGMII_TXD0", "RGMII_TXD1", "RGMII_TXD2", "RGMII_TXD3", "RGMII_TXC", "RGMII_MDC", "RGMII_MDIO", "+3V3_MAIN",
        "RGMII_RXD0", "RGMII_RXD1", "RGMII_RXD2", "RGMII_RXD3", "RGMII_RXC", "GND", "+3V3_MAIN", "GND",
    ];
    components.push(qfn_ic(
        "U9", "RTL8211FI-CG", "REALTEK_RTL8211FI_QFN32", "QFN-32_5X5MM",
        128.0, 118.0, 5.4, 8, 0.5, &u9_nets, true,
    ));
    components.push(smd_2pin(
        "Y3", "25.000MHz (ABM8)", "XTAL_25MHZ_ABM8", "XTAL_3225",
        BoardSide::Top, 128.0, 108.0, 0.0, 3.2, 2.5, 2.2, 1.0, 1.6, "ETH_XTAL_IN", "ETH_XTAL_OUT",
    ));
    components.push(smd_0402("C50", "18pF C0G", "CAP_0402_18PF", BoardSide::Top, 126.5, 104.5, 0.0, "ETH_XTAL_IN", "GND"));
    components.push(smd_0402("C51", "18pF C0G", "CAP_0402_18PF", BoardSide::Top, 129.5, 104.5, 0.0, "ETH_XTAL_OUT", "GND"));
    // Real RTL8211 datasheet 2.49k 1% RSET resistor!
    components.push(smd_0402("R40", "2.49k 1% (RSET)", "RES_0402_2K49_1PCT", BoardSide::Top, 122.0, 110.0, 0.0, "ETH_RSET", "GND"));
    components.push(smd_0402("R41", "330R", "RES_0402_330R", BoardSide::Top, 137.0, 110.0, 0.0, "ETH_LED_LINK", "ETH_LED_LINK_R"));
    components.push(smd_0402("R42", "330R", "RES_0402_330R", BoardSide::Top, 137.0, 107.5, 0.0, "ETH_LED_ACT", "ETH_LED_ACT_R"));
    components.push(smd_0402("C52", "100nF 16V", "CAP_0402_100NF", BoardSide::Bottom, 128.0, 118.0, 0.0, "+3V3_MAIN", "GND"));

    // J4: Wurth 7499111221A RJ45 MagJack (12-pin)
    let j4_nets = [
        "MDI0_P", "MDI0_N", "MDI1_P", "MDI1_N", "MDI2_P", "MDI2_N",
        "MDI3_P", "MDI3_N", "ETH_LED_LINK_R", "ETH_LED_ACT_R", "+3V3_MAIN", "GND",
    ];
    let j4_pins = j4_nets
        .iter()
        .enumerate()
        .map(|(i, &net)| SynthPinSpec {
            pin_number: format!("{}", i + 1),
            local_x_mm: -6.0 + ((i % 2) as f64) * 2.54,
            local_y_mm: -6.35 + ((i / 2) as f64) * 2.54,
            width_mm: 1.5,
            height_mm: 1.5,
            shape: PadShape::Circle,
            drill_mm: 0.9,
            net_name: Some(net.into()),
        })
        .collect();
    components.push(SynthComponentSpec {
        refdes: "J4".into(),
        part_value: "Wurth 7499111221A (GbE RJ45)".into(),
        device_name: "CONN_RJ45_MAGJACK_GBE".into(),
        footprint: "RJ45_WURTH_7499111221A".into(),
        side: BoardSide::Top,
        x_mm: 155.0,
        y_mm: 120.0,
        rotation_deg: 0.0,
        body_w_mm: 21.0,
        body_h_mm: 16.5,
        pins: j4_pins,
    });

    // ------------------------------------------------------------------
    // 10. Stage 9 — USB-C Port (J5), 5.1k CC Resistors, ESD (U10) & eFuse (U11)
    // ------------------------------------------------------------------
    let j5_nets = ["GND", "VBUS_USB", "USB_CC1", "USB1_DP", "USB1_DM", "USB_CC2", "VBUS_USB", "GND"];
    let j5_pins = j5_nets
        .iter()
        .enumerate()
        .map(|(i, &net)| SynthPinSpec {
            pin_number: format!("A{}", i + 1),
            local_x_mm: -3.2,
            local_y_mm: -3.5 + (i as f64) * 1.0,
            width_mm: 1.4,
            height_mm: 0.55,
            shape: PadShape::Rect,
            drill_mm: 0.0,
            net_name: Some(net.into()),
        })
        .collect();
    components.push(SynthComponentSpec {
        refdes: "J5".into(),
        part_value: "Amphenol 12401832E402A (USB-C)".into(),
        device_name: "CONN_USBC_RECEPTACLE".into(),
        footprint: "USBC_SMD_12401832".into(),
        side: BoardSide::Top,
        x_mm: 161.0,
        y_mm: 72.0,
        rotation_deg: 0.0,
        body_w_mm: 9.0,
        body_h_mm: 9.4,
        pins: j5_pins,
    });
    // Real USB-C 5.1k 1% CC pull-down resistors for sink/UFP detection!
    components.push(smd_0402("R50", "5.1k 1% (CC1)", "RES_0402_5K1_1PCT", BoardSide::Top, 151.0, 68.5, 0.0, "USB_CC1", "GND"));
    components.push(smd_0402("R51", "5.1k 1% (CC2)", "RES_0402_5K1_1PCT", BoardSide::Top, 151.0, 75.5, 0.0, "USB_CC2", "GND"));
    // U10: TI TPD4E05U06 Low-Cap ESD Protection Array
    let u10_nets = ["USB1_DP", "USB1_DM", "GND", "USB_CC1", "USB_CC2", "GND", "NC", "NC"];
    components.push(qfn_ic(
        "U10", "TPD4E05U06", "TI_TPD4E05U06_ESD", "USON-8_2.5X1MM",
        146.0, 72.0, 2.6, 2, 0.8, &u10_nets, false,
    ));
    // U11: TI TPS25947 eFuse protecting VBUS_USB from +5V_ALW
    let u11_nets = ["+5V_ALW", "+5V_ALW", "EN_3V3_MAIN", "GND", "VBUS_USB", "VBUS_USB", "GND", "+5V_ALW"];
    components.push(qfn_ic(
        "U11", "TPS25947", "TI_TPS25947_EFUSE", "VQFN-8_2.5X2.5MM",
        136.0, 72.0, 3.0, 2, 0.9, &u11_nets, true,
    ));
    components.push(smd_0603("C53", "10uF 10V X5R", "CAP_0603_10UF", BoardSide::Top, 141.0, 67.5, 0.0, "VBUS_USB", "GND"));

    // ------------------------------------------------------------------
    // 11. Stage 10 — M.2 Key-M NVMe Slot (J6), PCIe AC Caps & Clock Gen (U12)
    // ------------------------------------------------------------------
    let u12_nets = [
        "+3V3_MAIN", "PCIE_CLK_XIN", "PCIE_CLK_XOUT", "GND",
        "PCIE_REFCLK_RAW_P", "PCIE_REFCLK_RAW_N", "GND", "+3V3_MAIN",
        "I2C1_SCL", "I2C1_SDA", "GND", "+3V3_MAIN",
    ];
    components.push(qfn_ic(
        "U12", "9FGV0241", "RENESAS_9FGV0241_PCIECLK", "QFN-12_3X3MM",
        122.0, 48.0, 3.4, 3, 0.8, &u12_nets, true,
    ));
    components.push(smd_2pin(
        "Y4", "25.000MHz (ABM8)", "XTAL_25MHZ_PCIE", "XTAL_3225",
        BoardSide::Top, 114.0, 48.0, 0.0, 3.2, 2.5, 2.2, 1.0, 1.6, "PCIE_CLK_XIN", "PCIE_CLK_XOUT",
    ));
    components.push(smd_0402("R60", "33R", "RES_0402_33R", BoardSide::Top, 128.0, 46.5, 0.0, "PCIE_REFCLK_RAW_P", "PCIE_REFCLK_P"));
    components.push(smd_0402("R61", "33R", "RES_0402_33R", BoardSide::Top, 128.0, 49.5, 0.0, "PCIE_REFCLK_RAW_N", "PCIE_REFCLK_N"));
    // Real PCIe TX 100nF AC-coupling capacitors!
    components.push(smd_0402("C60", "100nF 16V X7R (PCIe AC)", "CAP_0402_100NF_PCIE", BoardSide::Top, 134.0, 42.0, 90.0, "PCIE_TX0_P", "PCIE_TX0_AC_P"));
    components.push(smd_0402("C61", "100nF 16V X7R (PCIe AC)", "CAP_0402_100NF_PCIE", BoardSide::Top, 136.0, 42.0, 90.0, "PCIE_TX0_N", "PCIE_TX0_AC_N"));
    components.push(smd_0603("C62", "22uF 10V X5R", "CAP_0805_22UF", BoardSide::Top, 128.0, 35.0, 0.0, "+3V3_MAIN", "GND"));

    // J6: TE Connectivity 2199230-4 M.2 Key-M Edge Connector (16 key signal/power pins)
    let j6_nets = [
        "GND", "+3V3_MAIN", "GND", "+3V3_MAIN", "PCIE_RX0_N", "PCIE_RX0_P", "GND", "PCIE_TX0_AC_N",
        "PCIE_TX0_AC_P", "GND", "PCIE_REFCLK_N", "PCIE_REFCLK_P", "GND", "SYS_RESET_N", "+3V3_MAIN", "GND",
    ];
    let j6_pins = j6_nets
        .iter()
        .enumerate()
        .map(|(i, &net)| SynthPinSpec {
            pin_number: format!("{}", i + 1),
            local_x_mm: -11.25 + (i as f64) * 1.5,
            local_y_mm: 2.2,
            width_mm: 0.75,
            height_mm: 1.8,
            shape: PadShape::Rect,
            drill_mm: 0.0,
            net_name: Some(net.into()),
        })
        .collect();
    components.push(SynthComponentSpec {
        refdes: "J6".into(),
        part_value: "TE 2199230-4 (M.2 Key-M NVMe)".into(),
        device_name: "CONN_M2_KEYM_NVME".into(),
        footprint: "M2_KEYM_TE_2199230".into(),
        side: BoardSide::Top,
        x_mm: 140.0,
        y_mm: 26.0,
        rotation_deg: 0.0,
        body_w_mm: 25.0,
        body_h_mm: 8.0,
        pins: j6_pins,
    });

    // ------------------------------------------------------------------
    // 12. Stage 11 — UART Console (J7) & 4-Pin PWM Fan Controller (J8 + Q7)
    // ------------------------------------------------------------------
    components.push(pin_header_1x("J7", "UART Console (3.3V TTL)", "HDR_UART_4P", 76.0, 14.0, 0.0, &["+3V3_ALW", "UART1_TX", "UART1_RX", "GND"]));
    components.push(pin_header_1x("J8", "Molex 47053-1000 (4P PWM Fan)", "HDR_FAN_PWM_4P", 102.0, 14.0, 0.0, &["GND", "+5V_ALW", "FAN_TACH", "FAN_PWM_OUT"]));
    // Q7: BSS138 SOT-23 Open-Drain PWM Level Shifter + Pull-ups
    components.push(SynthComponentSpec {
        refdes: "Q7".into(),
        part_value: "BSS138".into(),
        device_name: "MOSFET_N_BSS138_SOT23".into(),
        footprint: "SOT-23".into(),
        side: BoardSide::Top,
        x_mm: 108.0,
        y_mm: 22.0,
        rotation_deg: 0.0,
        body_w_mm: 3.0,
        body_h_mm: 2.6,
        pins: vec![
            SynthPinSpec { pin_number: "1".into(), local_x_mm: -0.95, local_y_mm: -1.0, width_mm: 0.65, height_mm: 0.85, shape: PadShape::Rect, drill_mm: 0.0, net_name: Some("FAN_PWM".into()) },
            SynthPinSpec { pin_number: "2".into(), local_x_mm: 0.95, local_y_mm: -1.0, width_mm: 0.65, height_mm: 0.85, shape: PadShape::Rect, drill_mm: 0.0, net_name: Some("GND".into()) },
            SynthPinSpec { pin_number: "3".into(), local_x_mm: 0.0, local_y_mm: 1.0, width_mm: 0.65, height_mm: 0.85, shape: PadShape::Rect, drill_mm: 0.0, net_name: Some("FAN_PWM_OUT".into()) },
        ],
    });
    components.push(smd_0402("R70", "10k", "RES_0402_10K", BoardSide::Top, 104.0, 22.0, 0.0, "+3V3_ALW", "FAN_TACH"));
    components.push(smd_0402("R71", "10k", "RES_0402_10K", BoardSide::Top, 112.0, 22.0, 0.0, "+5V_ALW", "FAN_PWM_OUT"));

    // ------------------------------------------------------------------
    // 13. Copper Pours on Inner Layers (Layer 1 = GND, Layer 2 = PWR)
    // ------------------------------------------------------------------
    // Continuous GND plane across inner layer 1
    pours.push(SynthPourSpec {
        layer_index: 1,
        net_name: "GND".into(),
        polygon_mm: vec![(3.0, 3.0), (167.0, 3.0), (167.0, 167.0), (3.0, 167.0)],
    });
    // Split PWR plane islands on inner layer 2
    pours.push(SynthPourSpec {
        layer_index: 2,
        net_name: "VIN_19V".into(),
        polygon_mm: vec![(12.0, 24.0), (62.0, 24.0), (62.0, 50.0), (12.0, 50.0)],
    });
    pours.push(SynthPourSpec {
        layer_index: 2,
        net_name: "+3V3_ALW".into(),
        polygon_mm: vec![(48.0, 52.0), (112.0, 52.0), (112.0, 72.0), (48.0, 72.0)],
    });
    pours.push(SynthPourSpec {
        layer_index: 2,
        net_name: "+5V_ALW".into(),
        polygon_mm: vec![(48.0, 76.0), (66.0, 76.0), (66.0, 102.0), (48.0, 102.0)],
    });
    pours.push(SynthPourSpec {
        layer_index: 2,
        net_name: "+1V05_CORE".into(),
        polygon_mm: vec![(46.0, 106.0), (112.0, 106.0), (112.0, 122.0), (46.0, 122.0)],
    });
    pours.push(SynthPourSpec {
        layer_index: 2,
        net_name: "+1V2_VDDQ".into(),
        polygon_mm: vec![(44.0, 125.0), (112.0, 125.0), (112.0, 152.0), (44.0, 152.0)],
    });
    pours.push(SynthPourSpec {
        layer_index: 2,
        net_name: "+3V3_MAIN".into(),
        polygon_mm: vec![(115.0, 22.0), (162.0, 22.0), (162.0, 134.0), (115.0, 134.0)],
    });

    // ------------------------------------------------------------------
    // 14. Routed Copper Tracks (TOP Layer 0 & BOTTOM Layer 3)
    // ------------------------------------------------------------------
    let add_track = |tracks: &mut Vec<SynthTrackSpec>, layer: usize, net: &str, w: f64, pts: Vec<(f64, f64)>| {
        tracks.push(SynthTrackSpec {
            layer_index: layer,
            net_name: net.into(),
            width_mm: w,
            points_mm: pts,
        });
    };

    // High-current power input trunk (TOP)
    add_track(&mut tracks, 0, "DC_IN_19V", 1.8, vec![(16.0, 36.1), (24.5, 36.0)]);
    add_track(&mut tracks, 0, "VIN_FUSED", 1.8, vec![(29.5, 36.0), (38.5, 36.0)]);
    add_track(&mut tracks, 0, "VIN_PROT", 1.8, vec![(33.5, 36.0), (43.8, 36.0)]);
    add_track(&mut tracks, 0, "VIN_19V", 1.6, vec![(49.2, 36.0), (54.0, 36.0), (54.0, 44.0), (36.5, 68.0), (36.5, 92.0), (24.0, 118.0), (24.0, 142.0)]);

    // Buck switch nodes & output power rails (TOP)
    add_track(&mut tracks, 0, "SW_5V", 1.4, vec![(31.5, 92.0), (36.5, 84.0), (42.3, 88.0)]);
    add_track(&mut tracks, 0, "+5V_ALW_RAW", 1.4, vec![(47.7, 88.0), (54.0, 88.0), (54.0, 95.0)]);
    add_track(&mut tracks, 0, "+5V_ALW", 1.2, vec![(55.4, 95.0), (66.0, 95.0), (66.0, 72.0), (136.0, 72.0)]);
    add_track(&mut tracks, 0, "SW_3V3", 1.4, vec![(31.5, 68.0), (36.5, 60.0), (42.3, 64.0)]);
    add_track(&mut tracks, 0, "+3V3_ALW_RAW", 1.4, vec![(47.7, 64.0), (54.0, 64.0), (54.0, 57.0)]);
    add_track(&mut tracks, 0, "+3V3_ALW", 1.0, vec![(55.4, 57.0), (64.0, 57.0), (64.0, 74.0)]);
    add_track(&mut tracks, 0, "+3V3_ALW", 0.7, vec![(64.0, 57.0), (86.0, 57.0), (86.0, 40.0)]);
    add_track(&mut tracks, 0, "SW_CORE", 1.6, vec![(26.6, 118.0), (31.9, 118.0)]);
    add_track(&mut tracks, 0, "+1V05_CORE_RAW", 1.6, vec![(40.1, 118.0), (45.3, 118.0)]);
    add_track(&mut tracks, 0, "+1V05_CORE", 1.6, vec![(50.7, 118.0), (62.0, 118.0), (74.0, 118.0), (82.0, 108.0), (95.0, 92.0)]);
    add_track(&mut tracks, 0, "SW_DDR", 1.4, vec![(26.1, 142.0), (32.3, 142.0)]);
    add_track(&mut tracks, 0, "+1V2_VDDQ_RAW", 1.4, vec![(37.7, 142.0), (42.6, 142.0)]);
    add_track(&mut tracks, 0, "+1V2_VDDQ", 1.2, vec![(45.4, 142.0), (60.0, 142.0), (74.0, 142.0), (85.0, 132.0), (95.0, 132.0)]);
    add_track(&mut tracks, 0, "+0V6_VTT", 0.8, vec![(61.6, 142.0), (65.5, 142.0), (76.0, 135.0), (95.0, 132.0)]);

    // DDR4 Parallel Data & Address Bus (TOP + BOTTOM matched fanout from U6 -> U7)
    for i in 0..8 {
        let bx = 90.5 + (i as f64) * 1.0;
        let dx = 90.8 + (i as f64) * 1.2;
        add_track(&mut tracks, 0, &format!("DDR4_DQ{i}"), 0.16, vec![(bx, 96.5), (bx, 112.0), (dx, 120.0), (dx, 134.5)]);
        add_track(&mut tracks, 3, &format!("DDR4_A{i}"), 0.16, vec![(bx, 95.5), (bx - 2.0, 108.0), (dx, 122.0), (dx, 133.5)]);
    }
    add_track(&mut tracks, 0, "DDR4_CK_P", 0.18, vec![(98.5, 96.5), (98.5, 114.0), (94.5, 124.5), (90.8, 132.5)]);
    add_track(&mut tracks, 0, "DDR4_CK_N", 0.18, vec![(99.5, 96.5), (99.5, 114.0), (95.5, 124.5), (92.0, 132.5)]);

    // QSPI NOR Boot Bus (U6 -> U8)
    for (idx, sig) in ["QSPI_CS_N", "QSPI_CLK", "QSPI_D0", "QSPI_D1", "QSPI_D2", "QSPI_D3"]
        .iter()
        .enumerate()
    {
        let y = 95.8 - (idx as f64) * 0.75;
        add_track(&mut tracks, 0, sig, 0.2, vec![(90.5, y), (83.0, y), (78.6, y)]);
    }

    // RGMII Gigabit Ethernet Bus (U6 -> U9 -> J4)
    for i in 0..4 {
        let y0 = 94.5 - (i as f64) * 1.0;
        let y1 = 119.5 - (i as f64) * 0.7;
        add_track(&mut tracks, 0, &format!("RGMII_TXD{i}"), 0.18, vec![(99.5, y0), (112.0, y0), (120.0, y1), (125.3, y1)]);
        add_track(&mut tracks, 3, &format!("RGMII_RXD{i}"), 0.18, vec![(99.5, y0 - 4.0), (113.0, y0 - 4.0), (121.0, y1 - 3.0), (125.3, y1 - 3.0)]);
    }
    for i in 0..4 {
        let yp = 120.0 - (i as f64) * 1.2;
        add_track(&mut tracks, 0, &format!("MDI{i}_P"), 0.2, vec![(130.7, yp), (144.0, yp), (149.0, 114.0 + (i as f64) * 2.54)]);
        add_track(&mut tracks, 0, &format!("MDI{i}_N"), 0.2, vec![(130.7, yp - 0.5), (144.0, yp - 0.5), (151.5, 114.0 + (i as f64) * 2.54)]);
    }

    // USB-C Differential Pair + VBUS (U6 -> U10 -> J5)
    add_track(&mut tracks, 0, "USB1_DP", 0.22, vec![(92.5, 87.5), (92.5, 72.8), (146.0, 72.8), (157.8, 71.5)]);
    add_track(&mut tracks, 0, "USB1_DM", 0.22, vec![(93.5, 87.5), (93.5, 72.0), (146.0, 72.0), (157.8, 72.5)]);
    add_track(&mut tracks, 0, "VBUS_USB", 1.2, vec![(137.5, 72.0), (157.8, 70.0)]);

    // PCIe Differential Pair (U6 -> C60/C61 -> J6) & RefClk (U12 -> J6)
    add_track(&mut tracks, 0, "PCIE_TX0_P", 0.18, vec![(98.5, 86.0), (118.0, 86.0), (134.0, 62.0), (134.0, 42.5)]);
    add_track(&mut tracks, 0, "PCIE_TX0_N", 0.18, vec![(99.5, 85.0), (119.0, 85.0), (136.0, 62.0), (136.0, 42.5)]);
    add_track(&mut tracks, 0, "PCIE_TX0_AC_P", 0.18, vec![(134.0, 41.5), (139.25, 28.2)]);
    add_track(&mut tracks, 0, "PCIE_TX0_AC_N", 0.18, vec![(136.0, 41.5), (140.75, 28.2)]);
    add_track(&mut tracks, 3, "PCIE_RX0_P", 0.18, vec![(98.5, 84.0), (116.0, 60.0), (136.25, 28.2)]);
    add_track(&mut tracks, 3, "PCIE_RX0_N", 0.18, vec![(99.5, 83.0), (117.0, 59.0), (134.75, 28.2)]);
    add_track(&mut tracks, 0, "PCIE_REFCLK_P", 0.18, vec![(128.5, 46.5), (145.25, 46.5), (145.25, 28.2)]);
    add_track(&mut tracks, 0, "PCIE_REFCLK_N", 0.18, vec![(128.5, 49.5), (143.75, 49.5), (143.75, 28.2)]);

    // Power-Sequencing & I2C Control Bus (EC U5 -> Regulators & SoC)
    add_track(&mut tracks, 3, "EN_1V05_CORE", 0.25, vec![(86.0, 43.8), (68.0, 43.8), (68.0, 114.0), (26.6, 114.0)]);
    add_track(&mut tracks, 3, "EN_1V2_DDR", 0.25, vec![(86.0, 44.6), (66.5, 44.6), (66.5, 139.0), (26.1, 139.0)]);
    add_track(&mut tracks, 3, "EN_3V3_MAIN", 0.25, vec![(86.0, 45.4), (64.0, 45.4), (64.0, 74.0)]);
    add_track(&mut tracks, 3, "I2C1_SCL", 0.22, vec![(89.8, 43.0), (94.0, 45.0), (94.0, 88.0), (90.5, 88.0)]);
    add_track(&mut tracks, 3, "I2C1_SDA", 0.22, vec![(89.8, 42.2), (94.0, 43.0), (95.0, 87.0), (90.5, 87.0)]);
    add_track(&mut tracks, 0, "UART1_TX", 0.22, vec![(86.0, 36.2), (74.73, 14.0)]);
    add_track(&mut tracks, 0, "UART1_RX", 0.22, vec![(85.0, 36.2), (77.27, 14.0)]);
    add_track(&mut tracks, 0, "FAN_PWM", 0.22, vec![(89.8, 39.0), (107.05, 21.0)]);
    add_track(&mut tracks, 0, "FAN_PWM_OUT", 0.25, vec![(108.0, 23.0), (105.81, 14.0)]);
    add_track(&mut tracks, 0, "FAN_TACH", 0.22, vec![(89.8, 38.2), (103.27, 14.0)]);

    // ------------------------------------------------------------------
    // 15. Inter-Layer Stitching & Signal Vias
    // ------------------------------------------------------------------
    let via_list: &[(&str, f64, f64)] = &[
        // GND perimeter stitching vias
        ("GND", 20.0, 12.0), ("GND", 50.0, 12.0), ("GND", 120.0, 12.0), ("GND", 150.0, 12.0),
        ("GND", 20.0, 158.0), ("GND", 60.0, 158.0), ("GND", 110.0, 158.0), ("GND", 150.0, 158.0),
        ("GND", 12.0, 50.0), ("GND", 12.0, 100.0), ("GND", 12.0, 145.0),
        // Power stage thermal & return vias
        ("GND", 34.0, 57.5), ("GND", 34.0, 81.5), ("GND", 24.0, 78.0), ("GND", 24.0, 118.0),
        ("GND", 24.0, 142.0), ("VIN_19V", 52.0, 36.0), ("VIN_19V", 52.0, 40.0),
        ("+3V3_ALW", 58.0, 57.0), ("+3V3_ALW", 84.0, 46.0), ("+5V_ALW", 58.0, 95.0),
        ("+1V05_CORE", 54.0, 118.0), ("+1V05_CORE", 66.0, 118.0), ("+1V05_CORE", 93.0, 92.0),
        ("+1V05_CORE", 97.0, 92.0), ("+1V2_VDDQ", 48.0, 142.0), ("+1V2_VDDQ", 93.0, 130.0),
        ("+1V2_VDDQ", 97.0, 130.0), ("+0V6_VTT", 68.0, 142.0), ("+3V3_MAIN", 68.0, 74.0),
        ("+3V3_MAIN", 124.0, 118.0), ("+3V3_MAIN", 132.0, 32.0),
        // Signal transition vias (DDR4 address, PCIe RX, EC enables)
        ("EN_1V05_CORE", 68.0, 43.8), ("EN_1V05_CORE", 68.0, 114.0),
        ("EN_1V2_DDR", 66.5, 44.6), ("EN_1V2_DDR", 66.5, 139.0),
        ("I2C1_SCL", 94.0, 47.0), ("I2C1_SDA", 95.0, 47.0),
        ("PCIE_RX0_P", 116.0, 60.0), ("PCIE_RX0_N", 117.0, 59.0),
        ("RGMII_RXD0", 113.0, 90.5), ("RGMII_RXD1", 113.0, 89.5),
        ("RGMII_RXD2", 113.0, 88.5), ("RGMII_RXD3", 113.0, 87.5),
    ];
    for &(net, vx, vy) in via_list {
        vias.push(SynthViaSpec {
            net_name: net.into(),
            x_mm: vx,
            y_mm: vy,
            outer_mm: 0.65,
            drill_mm: 0.30,
        });
    }

    // ------------------------------------------------------------------
    // 16. Board Silkscreen Markings
    // ------------------------------------------------------------------
    texts.push(SynthTextSpec {
        text: "E.I.S.L.E.R. ATLAS-M1 REV 1.0 (SYNTHETIC REFERENCE MOTHERBOARD)".into(),
        side: BoardSide::Top,
        x_mm: 24.0,
        y_mm: 162.0,
    });
    texts.push(SynthTextSpec {
        text: "19V DC-IN".into(),
        side: BoardSide::Top,
        x_mm: 12.0,
        y_mm: 22.0,
    });
    texts.push(SynthTextSpec {
        text: "3V3/5V ALW BUCK".into(),
        side: BoardSide::Top,
        x_mm: 18.0,
        y_mm: 103.0,
    });
    texts.push(SynthTextSpec {
        text: "CORE 1V05 / DDR 1V2".into(),
        side: BoardSide::Top,
        x_mm: 18.0,
        y_mm: 152.0,
    });
    texts.push(SynthTextSpec {
        text: "M.2 KEY-M NVME".into(),
        side: BoardSide::Top,
        x_mm: 130.0,
        y_mm: 17.0,
    });
    texts.push(SynthTextSpec {
        text: "BOTTOM BGA DECOUPLING ARRAY".into(),
        side: BoardSide::Bottom,
        x_mm: 86.0,
        y_mm: 84.0,
    });

    SyntheticBoardSpec {
        layers: vec![
            "TOP".into(),
            "GND".into(),
            "PWR".into(),
            "BOTTOM".into(),
        ],
        // Standard 170 x 170 mm Mini-ITX board outline with 3 mm corner chamfers
        outline_polygon_mm: vec![
            (3.0, 0.0),
            (167.0, 0.0),
            (170.0, 3.0),
            (170.0, 167.0),
            (167.0, 170.0),
            (3.0, 170.0),
            (0.0, 167.0),
            (0.0, 3.0),
        ],
        components,
        vias,
        tracks,
        pours,
        texts,
    }
}

fn main() {
    let spec = build_atlas_m1();
    let bytes = encode_synthetic_brd(&spec);

    let out_dir = Path::new("examples");
    fs::create_dir_all(out_dir).expect("failed to create examples directory");
    let out_path = out_dir.join("eisler-atlas-m1.brd");
    fs::write(&out_path, &bytes).expect("failed to write examples/eisler-atlas-m1.brd");

    // Immediately verify round-trip loading via the public project loader!
    let loaded = load_project_from_path(&out_path).expect("failed to parse generated Atlas-M1 board");
    let summary = loaded.board.summary();
    assert_eq!(
        summary.bytes_parsed, summary.file_size_bytes,
        "generated board must parse 100% of bytes"
    );

    println!(
        "Generated {} ({} bytes): {}x{} mm, {} layers, {} components ({} TOP / {} BOT), {} pads, {} nets ({} connected), {} vias, {} tracks ({} segs), {} pours",
        out_path.display(),
        bytes.len(),
        summary.width_mm,
        summary.height_mm,
        summary.layers.len(),
        summary.component_count,
        summary.top_component_count,
        summary.bottom_component_count,
        summary.pad_count,
        summary.net_count,
        summary.connected_net_count,
        summary.via_count,
        summary.track_count,
        summary.track_segment_count,
        summary.pour_count,
    );
}
