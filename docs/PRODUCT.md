# Product

<!-- impeccable:product-schema 1 -->

## Platform

Web (browser-native WebAssembly app and optional self-hosted server), plus Rust CLI and library.

## Users

3D printing hobbyists, batch sellers, and small FDM print farms (Snapmaker U1, Bambu Lab, Prusa, and 197 total printer profiles) printing batches of identical parts from STL or 3MF files. They work at a desktop alongside their slicer and want dense, collision-free plates and daytime/overnight batch schedules without manual part placement.

## Product Purpose

Goat Packer arranges copies of a single 3D part for maximum build-plate density using contour-aware 2D nesting and outputs an editable 3MF project (plus multi-plate print schedules). Success means downloading a ready-to-slice 3MF that fits more parts than manual or bounding-box auto-arrange while respecting supports, clearances, and the prime tower.

## Positioning

Rotates and nests real part contours across height slices, support footprints, and the prime tower rather than axis-aligned bounding boxes; preserves 3MF painting, modifiers, and filament assignments; estimates print time and filament use to plan daytime and overnight batches.

## Operating Context

Goat Packer ships in two web modes plus a CLI:

1. **Free standalone browser mode (default public web app at `goatpacker.top/pack`):**
   - No sign-up, login, or server uploads required.
   - Runs locally in the browser via WebAssembly (`packer.wasm` for packing, `schedule.wasm` for scheduling) with 197 built-in printer profiles and a flat sample model.
   - Source files, packed plates, and local schedules stay in the browser (IndexedDB).
2. **Self-hosted server mode (Docker Compose stack or local Axum server):**
   - Adds user accounts (login + password), persistent job history, background workers, sandboxed slicer probes (Bambu Studio / OrcaSlicer), vendor STL templates, and multi-printer AMS/filament-change calibration.
   - Typical flow: upload 3MF → pick printer profile → pack (probe, pack, assemble, optional G-code check) → download 3MF or send to schedule.
3. **CLI & Rust library (`goat-cli`, `crates/packer`):**
   - Scriptable offline packing, full slicer verification (`--verify`), and batch scheduling.

## Capabilities and Constraints

- **Bilingual UI (EN + RU):** Language switcher in the header (`EN` / `RU`), persisted in `localStorage` and initialized from the browser locale.
- **Deterministic layout search:** Packing runs deterministically for a given model, profile, and settings; intermediate partial plates are not streamed mid-search.
- **Honest results:** Copy-count gains depend on part geometry, supports, and clearances and are not guaranteed for every model; users are always advised to inspect the slice preview in their slicer before printing.
- **Server accounts (self-hosted mode only):** Login + password with no email integration; password resets use an admin-issued one-time token. There is no payment or billing system.

## Brand Commitments

Name: **Goat Packer**. Visual theme "Paper & Spark": `IBM Plex Sans` and `JetBrains Mono`, light paper background or dark surface; orange for primary actions, blue for contours, muted teal for schedule timelines. Palette and component examples live in [DESIGN.md](DESIGN.md).

## Product Principles

- Keep progress and results on the same page where the job was started; no unnecessary navigation just to check status.
- Show real geometry and layout data rather than decorative animations whenever real data is available.
- Keep internal solver/pipeline jargon out of user-facing copy.
- Keep common controls visible and tuck expert/rare settings out of the way.
