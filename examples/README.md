# E.I.S.L.E.R. Reference Motherboard (`eisler-atlas-m1.brd`)

**Atlas-M1 Rev 1.0** is a **100% invented, clean-room, open-source reference motherboard** created specifically for the E.I.S.L.E.R. repository. Although the board itself is fictional, its electrical topology, voltage regulation dividers, power sequencing, bus routing, decoupling placement, and component part numbers are modeled on real-world embedded motherboard engineering so you can explore realistic repair-bench workflows immediately after cloning the repo.

> [!NOTE]
> `examples/eisler-atlas-m1.brd` is generated programmatically from [`crates/eisler-core/examples/generate_atlas_m1.rs`](../crates/eisler-core/examples/generate_atlas_m1.rs) and is intentionally un-ignored in `.gitignore`. All other `*.brd` files remain strictly gitignored.

---

## Board Specifications

- **Form Factor:** 170.0 mm × 170.0 mm Mini-ITX (chamfered corners, 4× M3 plated `GND` mounting holes `H1`–`H4`)
- **Stackup (4 Copper Layers):** `TOP` (Signal + Power), `GND` (Solid Ground Plane), `PWR` (Split Rail Planes), `BOTTOM` (Secondary Routing + Under-BGA Decoupling)
- **Format:** Binary `.brd` v17.2 (`0x00140400`, 0.01 mil internal precision)

---

## Electrical Architecture & Real Component BOM

| Subsystem | RefDes | Real Part Number | Electrical Role & Key Details |
| :--- | :--- | :--- | :--- |
| **19V Input & Protection** | `J1`, `F1`, `D1`, `Q1`, `R3` | Molex `39-01-2040`, Littelfuse `0451010` (10A), `SMBJ20A` (20V TVS), Infineon `BSC014N04LS`, Vishay `WSL2512` (`10 mΩ 1%`) | Reverse/overvoltage protection + Kelvin current-sense shunt (`ISENSE_P`/`ISENSE_N`) feeding `VIN_19V`. |
| **Always-On 5V / 3.3V Dual Buck** | `U1`, `Q2`–`Q5`, `L1`–`L2`, `JP1`–`JP2` | TI `TPS51225CRUKR`, Vishay `SiRA14DP` (×4), Bourns `SRP6540` (`2.2 µH` / `3.3 µH`), Panasonic polymer caps | Real TPS51225C $V_{\text{ref}} = 2.0\text{ V}$ dividers: `15.0k / 10.0k` = **5.00 V** (`+5V_ALW`), `6.49k / 10.0k` = **3.30 V** (`+3V3_ALW`); 0Ω isolation jumpers `JP1`/`JP2`. |
| **SoC Core Rail (`+1V05_CORE`)** | `U2`, `L3`, `R13`, `C15`–`C16` | TI `TPS53355DQPR` (30A Sync Buck), Würth `744325068` (`0.68 µH`), `5 mΩ` shunt | Real TPS53355 $V_{\text{ref}} = 0.6\text{ V}$ divider: `7.50k / 10.0k` = **1.05 V**, enabled by EC `EN_1V05_CORE`. |
| **DDR4 Rails (`+1V2_VDDQ`, `+0V6_VTT`)** | `U3`, `L4`, `JP3`, `U4` | MPS `MPQ8636GLE` (20A Buck), Bourns `SRP6540-1R0M`, TI `TPS51200DRCR` (VTT Terminator) | `10.0k / 10.0k` = **1.20 V** (`+1V2_VDDQ`), resistor divider `R18`/`R19` generating `0.60 V` `DDR_VREF` into `U4` for `+0V6_VTT`. |
| **Embedded Controller / Sequencer** | `U5`, `Y1`, `J2`, `J3`, `D2` | STMicroelectronics `STM32G071RBT6`, Abracon `ABM8-8.000MHz`, Nexperia `PESD5V0S1BL` | Powered by `+3V3_ALW`; monitors `PGOOD_*` & shunt sense, sequences `EN_1V2_DDR` → `EN_1V05_CORE` → `EN_3V3_MAIN`, serves `I2C1` (4.7kΩ pull-ups `R20`/`R21`). |
| **Main Application SoC** | `U6`, `Y2`, `C30`–`C41` | NXP `MIMX8ML8DVNLZAB` (i.MX8M Plus), TXC `7M-24.000MAAJ-T` | 10×10 BGA grid with 12× **BOTTOM-side** `100 nF` 0402 decoupling capacitors (`C30`–`C41`) directly under the package. |
| **DDR4 Memory** | `U7`, `R30`, `R31`, `C42`–`C46` | Micron `MT40A512M16LY-062E` (8Gb DDR4) | Connected to `U6` DQ/Address/Clock buses, with JEDEC `240 Ω 1%` ZQ calibration resistor (`R30`) and `100 Ω` differential clock terminator (`R31`). |
| **QSPI NOR Boot Flash** | `U8`, `R35`, `C47` | Winbond `W25Q128JVSIQ` (SOIC-8) | Connected to `U6` QSPI bus with `10 kΩ` `/CS` pull-up (`R35`) and `100 nF` bypass cap (`C47`). |
| **Gigabit Ethernet** | `U9`, `Y3`, `R40`, `J4` | Realtek `RTL8211FI-CG`, Abracon `ABM8-25.000MHz`, Würth `7499111221A` MagJack | RGMII bus to SoC, `2.49 kΩ 1%` datasheet `RSET` resistor (`R40`), 4× MDI differential pairs + `330 Ω` LED current limiters (`R41`/`R42`). |
| **USB-C Data & Power** | `J5`, `U10`, `U11`, `R50`–`R51` | Amphenol `12401832E402A`, TI `TPD4E05U06` ESD array, TI `TPS25947` eFuse | Compliant `5.1 kΩ 1%` `CC1`/`CC2` pull-down resistors (`R50`/`R51`) for sink detection + ESD clamping + VBUS eFuse protection. |
| **M.2 Key-M NVMe & PCIe Clock** | `J6`, `U12`, `Y4`, `C60`–`C61` | TE `2199230-4`, Renesas `9FGV0241` Clock Gen, `100 nF` X7R TX AC-coupling caps | `33 Ω` series damping on `PCIE_REFCLK_P/N` (`R60`/`R61`) and `100 nF` AC-coupling capacitors (`C60`/`C61`) on `PCIE_TX0_P/N`. |
| **Console & PWM Fan** | `J7`, `J8`, `Q7`, `R70`–`R71` | Molex `47053-1000`, ON Semi `BSS138` (SOT-23) | 3.3V TTL UART header + 4-pin PWM fan header with open-drain `BSS138` PWM buffer and `10 kΩ` tach pull-up. |

---

## Regenerating the File

```powershell
cargo run --release -p eisler-core --example generate_atlas_m1
```
