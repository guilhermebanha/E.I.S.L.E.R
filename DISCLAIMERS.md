<!--
  E.I.S.L.E.R. — Legal, Safety, Independence, and Privacy Disclaimers
  Kept intentionally vendor-neutral, transparent, and readable for every contributor and user.
-->

# Disclaimers

> **E.I.S.L.E.R.** (*Every Interconnection Starts as Logic, Evolves into Reliability*) is a 100% independent, clean-room, open-source **read-only PCB layout reader**.

Please read the following four notices carefully before using E.I.S.L.E.R. to inspect circuit boards or reference hardware layouts.

---

## 1. Independent Project & Zero Affiliation

E.I.S.L.E.R. is an independent, clean-room, open-source software project developed from scratch in Rust and TypeScript. It has **zero correlation, affiliation, sponsorship, endorsement, or shared codebase** with:

- any other PCB viewer, boardview tool, or electronic design automation (EDA) suite (such as OpenBoardView, KiCad, or commercial PCB viewers);
- any motherboard, laptop, workstation, or electronics hardware manufacturer; or
- any third-party repair service, schematic repository, or boardfile distribution platform.

E.I.S.L.E.R. bundles **no third-party viewer binaries, dynamic libraries (DLLs), or external SDKs**. All source code is written cleanly from scratch using permissive open-source dependencies (`MIT`, `Apache-2.0`, `0BSD`, `ISC`, and `Zlib`). Any open-source community tools mentioned here are cited strictly for neutral category context and share no affiliation or code with E.I.S.L.E.R.

---

## 2. Read-Only Viewer Scope

E.I.S.L.E.R. is strictly a **read-only PCB layout reader**:

- It reads user-supplied board layout files in memory solely to render board geometry, copper layers, piece numbers (reference designators), component values, pins, vias, and electrical connectivity.
- It **does not** modify, patch, convert, export, or edit proprietary layout files.
- It **does not** function as a PCB design or authoring suite.
- It **does not** circumvent, emulate, or bypass any third-party software licensing, DRM, or access control mechanism.

---

## 3. User-Supplied Files & Hardware Safety ("AS IS")

- **User Responsibility for Loaded Files:** Users are solely responsible for ensuring they have the legal right and authorization to possess and open any board layout files, archives (`.zip`), or project folders they load into E.I.S.L.E.R. This repository does **not** distribute real-world proprietary motherboard files; the included `examples/eisler-atlas-m1.brd` file is a 100% synthetic, invented reference board created purely for testing and demonstration.
- **Provided "AS IS" With Zero Warranty:** In accordance with the [`GNU General Public License v3.0 (GPL-3.0-or-later)`](./LICENSE), E.I.S.L.E.R. is provided strictly **"AS IS"**, without warranty of any kind, express or implied—including, without limitation, warranties of accuracy, completeness, merchantability, or fitness for a particular purpose.
- **Electronics & Bench Safety:** Binary layout files vary across revisions, and parser edge cases, layer inversions, rotation conventions, or board-revision differences can cause rendered coordinates, pin numbers, or net labels to differ from a physical PCB. Any electronics troubleshooting, diagnostics, multimeter probing, thermal inspection, soldering, or rework performed while referencing E.I.S.L.E.R. is **solely at the user's own risk**. Always verify continuity, pin-1 orientation, polarity, and voltage levels directly on the physical hardware with calibrated test instruments before applying power or rework.

---

## 4. Privacy & Zero Data Collection

E.I.S.L.E.R. is engineered to be **100% local and offline-first**:

- **No accounts and no logins:** The application never asks for credentials, API keys, or user registration.
- **Zero telemetry and zero analytics:** E.I.S.L.E.R. collects no usage metrics, no crash reports, no filenames, and no board metadata.
- **Zero outbound network connections:** The local HTTP Web UI and embedded MCP server bind strictly to loopback (`127.0.0.1`) by default, bundle all frontend assets directly inside the executable, and load no external fonts, scripts, or CDNs.
- **In-memory archive handling:** User-supplied `.zip` board bundles are read and unpacked locally in memory without transmitting files anywhere off the machine.
