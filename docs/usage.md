# Usage and parameters

[Русский](usage.ru.md) · [README](../README.md) · [Architecture](architecture.md) · [Packing search](packing-search.md) · [Packing safety](packing-safety.md)

Detailed usage for the Goat Packer CLI, browser edition, local web app, schedulers and calibration tools. For the project overview and short build/run steps, see the [README](../README.md).

## Quick start and browser edition

**[Printer directory](https://goatpacker.top/printers)** · 197 profiles from 10 manufacturers in the browser edition. The Snapmaker U1, Bambu Lab A2L and P1S have been tested extensively on real prints. For other printers, check each profile's test status and preview the slice before printing. The self-hosted worker uses a smaller catalog tied to its slicer versions; see the [catalog notes](catalog/README.md).

**Browser · no installation.** Open [Goat Packer Free](https://goatpacker.top/pack), choose **Open sample · Snapmaker U1** and click **Pack on this device**. Keep the tab open, then download the 3MF. The sample is a separate flat goat tag, not the production figurine in the video demo.

Free runs locally, using multithreaded WebAssembly for packing where available. No account or model upload is required. Open a single-object 3MF with a supported printer, or select a printer for an STL. An STL contains geometry only, so the app starts from basic single-color settings without supports. Check machine, material and slicing settings before printing.

**[Print scheduling](https://goatpacker.top/schedule)** also runs in your browser. Select **Schedule print** after packing, or open a single filled 3MF plate. Set the working hours and setup time to get a CSV, JSON report and one multi-plate 3MF with the required batch sizes. Jobs stay in this browser until deleted or site data is cleared.

**Self-hosted server.** Run the [full stack](../deploy/README.md) for background jobs, multi-printer schedules, automatic calibration, STL templates, custom beds and Tree Hybrid slicer probes. A managed paid cloud service is not available. The static Free edition can be deployed separately.

### Development portal and workspace

`crates/packer` is the embeddable engine, `crates/jobs` the file-oriented library, `apps/cli` the command-line tools, and `apps/server` the Axum API and native worker. The CLI and web server **call the same Rust library directly**. Native packing measures enabled Tree Hybrid supports with single-object slicer probes and otherwise uses the support model where possible. Time and material forecasting, schedules and STL templates do not need a slicer. Full-plate G-code verification is an explicit CLI operation. The React/TypeScript client lives in `frontend/`.

```sh
./deploy/dev-portal-api.sh                        # account API + persistent development PostgreSQL (Docker)
# in a second terminal
cd frontend && bun install --frozen-lockfile && bun run dev
```

Open <http://localhost:3007>. See server configuration in `apps/server/README.md`, [frontend and WASM](../frontend/README.md), and [deployment](../deploy/README.md).

## Automatic placement from an original 3MF

Open the **original single-object 3MF** and start packing. New Free jobs use dense packing and automatic orientation by default. Leave the tower width blank. This path requires no measurements, installed slicer or model upload.

On eligible Bambu manual tree projects the packer searches the original angle and oblique directions relative to the principal axis of the part, with different tower widths. The symmetric layout is only a seed. Trees are recomputed for each actual angle and positions are corrected on a finer grid before independent raster and vector checks. The corresponding Snapmaker Orca search keeps the original 0°/180° pair because of differences between slicer builds on oblique roofs. In the regular search an alternative tower replaces the incumbent only if it fits more copies. See `auto_tower_width_mm` in the report.

Support footprints may overlap **each other** by default. Restrictions against neighbouring bodies, the tower and plate edges still apply. Browser supports are predictions (`support_source: model`), not toolpaths. Check the slice in the intended slicer before printing. Counts depend on the input; unsupported projects may be refused.

For a fixed width enter it explicitly. To keep the original orientation, disable auto orientation and enter zero. Repack an old job to recalculate it; past results are not overwritten.

## Reusing measured tree supports in Free

The browser cannot run an installed slicer. Without matching observations, Free predicts an envelope for several possible trees. It may reserve more room than a measured tree. “Precise” does not run a slicer.

1. Measure a single part in the native packer. You can run `--orientation auto` first and read `orientation.turn_deg` from its report. The 30° below is just an example. Export at a fixed angle, with a profile pointing to your slicer and a **new** file name.

```sh
./target/release/colored_3mf_packer --source input.3mf --profile profiles/p1s.json \
  --support-source probe --orientation 30 --export-probes measured.3mf \
  --probe-library ./measurements --output packed.3mf --verify
```

2. For supported Bambu Studio 02.09 and OrcaSlicer 2.5 projects, open `measured.3mf` in Free **or** use **Settings → Advanced → Import JSON** to import the JSON from `measurements/` and open the original `input.3mf`. Import one object or an array of objects (16 MiB per entry, 32 MiB total). Each import replaces the library in this browser. Only import measurements you trust.
3. Leave the angle blank or turn on rotation search and start a **new** job. Typing 0 keeps the original orientation. A complete unturned set takes priority, followed by an unambiguous measured turn. Check for saved measurements in the result or `support_source: saved_probe` in the report. An edited or recompressed archive, a different profile, tower settings or an unmeasured manual angle can prevent a match. Free then uses a prediction or stops if prediction is unsupported.
4. Measurements contain geometry, not a saved layout. A new pack is geometrically checked but not sliced. Check it in the actual slicer build you use. If native verification needed a repack (`repacked: true`), the initial observations do not include what the final slice taught the packer. Use the verified `packed.3mf` for that run.

For unrecognized OrcaSlicer versions the tower prediction covers both supported releases, using the larger footprint and compatible anchor positions. An explicitly pinned slicer version takes priority.

### Trying four rotations

For a 3MF in Free, turn off automatic rotation search and select an additional rotation pair under Advanced. Choose +60°, −60° or +90° relative to the main pair. For example, a 35° turn and +60° use 35°, 215°, 95° and 275°. The CLI equivalent is `--orientation 35 --rotations 0,180,60,240`. This can fill gaps along the edges, but costs more memory and time and is not guaranteed to improve the count. Compare with the standard run. For a measured layout, export all four rotations together: the packer never turns measured supports to an unobserved angle.

## Build and tests

```bash
cargo build --release -p goat-cli
cargo test --release --workspace --locked
```

Tests are self-contained: real regression contours/STL and small synthetic 3MFs live in `tests/fixtures/`. No sibling asset directories, symlinks, network or installed slicer are needed for the Rust test suite. With dependencies cached, use `cargo test --offline --release --all`.

The packer canonicalizes XY rotation/translation and searches deterministic no-fit maps, including mixed orientations. The thread count does not change the result. Geometry is rasterized at `--resolution`; this remains a heuristic, not a proof of globally optimal packing. Probe footprints with orientation-dependent supports stay locked to their original orientation. See [algorithm, limitations and reproducible benchmarks](packing-search.md).

The native CLI uses the slicer in the printer profile for probes and final slice verification.

## Packing CLI

```bash
./target/release/colored_3mf_packer --source in.3mf --profile profiles/p1s.json --output out.3mf
```

| Flag | Default | Meaning |
| --- | --- | --- |
| `--source` | — | source 3MF with exactly one object |
| `--profile` | — | printer profile JSON (`profiles/`) |
| `--output` | — | packed 3MF to write |
| `--work-dir` | `<output>.work` | scratch dir for slicer runs |
| `--rotations` | `0,180` | rotation classes the layout may use, degrees about the object's centre; supports are probed per class |
| `--support-source` | `auto` (native) | `auto`: live probes for Tree Hybrid, Organic with an explicit interface filament, single-extruder multimaterial Orca 2.5 towers, or on model refusal; `model`: predictions only; `probe`: always measure; `offline`: optional matching measurements or the model, never a slicer |
| `--export-probes` | off | on a native Bambu Studio 02.09 or OrcaSlicer 2.5 `probe` run, write a **single-object** input 3MF with reusable observations; `--probe-library DIR` optionally installs them for the original file too |
| `--cache-dir` | off | keeps the support probes between runs (key: meshes, paint, project settings, slicer binary, rotation); a hit runs no slicer |
| `--verify` | off | slice the assembled plate and check it (support contacts, GUI rules, bed, tower); learns once and repacks, leftovers are fatal. `--finish-state` implies it; a time window alone does not |
| `--finish-state` | — | verify the plate of a saved `<output>.state.json` without packing again |
| `--clearance` | `0.7` | gap between objects, mm |
| `--resolutions` | `0.25,0.2` (`fast`: `0.25`) | precise dense jobs with measured manual Organic trees on Bambu add 0.16 mm. Explicit levels take precedence. `--resolution X` = just `X` |
| `--resolution` | `0.25` | single raster cell size, mm |
| `--attempts` | `16000` | deterministic search effort; stops when the finite strategy portfolio is exhausted |
| `--layout` | `dense` | `dense`: every packing method, the most copies (edges filled off the lattice where that fits more); `grid`: regular rows and lattices only, faster |
| `--prefer-regular` | `0` | a regular layout ranks as N copies more than an irregular one |
| `--orientation` | `0` | turn all classes by N degrees; if omitted in `offline`, use the only complete measured turn or 0°. `auto` prefers a complete set of measurements; otherwise it shortlists turns on a 5° grid. `exhaustive` screens the whole grid. After screening, 0° and the best screened turn get a full pack |
| `--precision` | `precise` | `fast`: the support union drawn on a raster and one resolution level |
| `--support-margins` | slicer's calibrated | `FIRST_LAYER:BAND` growth of the predicted supports, mm |
| `--support-overlap-mm` | unlimited | how far printed supports (patch past the body) of different objects may overlap, mm; `0` = supports may touch but not overlap. Bodies still keep `--clearance` from anything foreign; no-op without detected supports |
| `--nozzle-clean` | off | inject periodic nozzle wipes into Layer Change G-code: `global,every=10` (whole print) or `from-z=6.6,every=1` (only from a height) |
| `--time-window-hours` | off | keep only as many objects as finish within N hours (corrected time, see below) |
| `--ams-correction` | off | correct the slicer estimate by the profile's real filament change duration (`filament_change_seconds`); no-op on tool changers |
| `--change-seconds` | profile | real duration of one filament change, s (0–600); implies `--ams-correction` |
| `--time-margin-pct` | `10` | safety margin on the corrected time, % (0–50) |
| `--prep-min` | `0` | fixed per-plate preparation time (bed swap, loading), minutes |
| `--no-centre` | off | with a time window: keep the packing order instead of gathering objects around the plate centre |

### Legacy options mentioned by older CLI versions

These fields appeared in older CLI documentation. The current search is deterministic and does not rely on randomness or a thread-dependent stop; the entries are kept here for reference.

| Flag | Default | Meaning |
| --- | --- | --- |
| `--angle-step` | `2.0` | rotation step, degrees |
| `--candidates` | `2400` | compatibility with the old CLI; free positions are now checked exhaustively |
| `--stall` | `0` | compatibility; there is no longer a stop that depends on thread completion order |
| `--seed` | `20270831` | compatibility/report field; layout no longer depends on randomness |

### Support source, output files and checks

The native web worker and CLI both use `--support-source auto`. Upload an ordinary single-object 3MF: for enabled Tree Hybrid the worker slices one copy per rotation class 3–8 times, then packs the measured contours. No calibration or specially prepared file is needed. The browser offers the server for these jobs before the upload. Suitable probes are reused when a cache is available; WASM cannot run a slicer. Every output is checked against the packer's geometry. The adjacent state and report record the count, supports, tower, layout and `final_sliced`. Only explicit CLI verification checks the final G-code.

For the offline CLI, explicit `--support-source model` remains available: for automatic Tree Hybrid from the plate in Bambu Studio 02.09 at a fixed layer it gives a prediction, usually less dense.

[Bambu Studio 02.09 Tree Hybrid](tree-hybrid.md) is supported without a slicer for automatic trees on the build plate with fixed layer heights. Packing reserves the estimated feet, branches and interfaces; the output keeps `tree_hybrid`. In the optional CLI `offline` mode, pass a one-object `--export-probes` 3MF; the packer reuses the measured contours at matching rotations, not a saved layout.

Next to the packed project the packer writes `<output>.verification.json` with the object count and tower bounds, plus `supports_detected`, `support_overlap_mm`, the support check result (`support_rule`, `support_patch_learned`, `support_collisions`), `tower_relocated_to` when the tower moved, and the `time` block (estimate source, selected object count, corrected seconds; with a window also `heat_zone`).

An independent exact-geometry check on any output:

```bash
./target/release/verify_outputs <stl> <placements.json> <packed.3mf>
```

It checks minimum gap, edge margin, purge-line gap, keepouts, transforms and ZIP CRC. It measures gaps between the objects' mesh silhouettes, not `--support-overlap-mm` (printed supports): support overlap is verified only by the packer's own checks.

## Supports and the prime tower

A neighbour's supports may touch an object's first-layer body (a support base may touch, never overlap, a neighbour's first layer) but keep 0.5 mm from its body above layer 0; silhouettes keep `--clearance` from each other. The packer picks the tower position inside the range the slicer GUI keeps for the project (it differs per slicer), and the copy of each rotation class with the most room around it is the first in the 3MF: the slicer prints one set of supports per class under the first copy's conditions.

With `--verify` the packer slices the plate, checks every layer for supports touching a foreign body and the GUI rules, learns what it printed on a failure and repacks once; if collisions remain it rolls back to the strict rule (supports do not enter foreign silhouettes), and anything left is fatal. It also checks the tower box against the reserved one.

For organic tree supports, you can select a specific **support interface filament** when all colours are standard, non-soluble PETG or all PLA, the project declares their material flags, and the base filament is automatic. The packer retains the selected slot and reserves extra room for potential prime-tower changes. Soluble interfaces, dedicated support materials, mixed materials and zero-gap roofs are outside this model. Check the final slice before printing.

## Time window

With `--time-window-hours`, the packer evaluates prefixes of the full layout, keeps the largest one that fits **by estimate**, validates it and writes the project. Corrected seconds = `(estimate + changes × (real − assumed change time) + preparation) × (1 + margin)`. The default estimate uses layer geometry, flow and speeds, inter-object moves and plate-level tool changes. Allow for heating and startup with `--prep-min`. The job fails if even one copy does not fit. `time.source` is `model`; only an explicit offline `--verify` uses slice measurements (`slice`).

## Nozzle clean

`--nozzle-clean from-z=6.6` injects a periodic nozzle-wipe macro into the packed project's Layer Change G-code: every layer from a given height (`from-z=H[,every=N]`) or every N layers for the whole print (`global[,every=N]`; `every` defaults to 10 for `global`, 1 for `from-z`). The wipe moves come from the printer profile (`nozzle_clean_gcode`): raw G1 moves to the back chute on P1/X1 (no G150.x firmware macros there), native `G150.3` + `G150.1` on A2/P2/H2. A profile without that field (Snapmaker) fails with an explicit error. Useful wherever white prints on top of red: on Goat 3 that zone is z 6.6–8.6 mm, so `from-z=6.6` cleans exactly it.

For projects that did not come out of the packer:

```bash
./target/release/nozzle_clean_inject --source in.3mf --output out.3mf \
  --profile profiles/p1s.json --nozzle-clean from-z=6.6
```

Human-pasteable versions for the Bambu Studio / Orca UI live in `gcode/`.

## Scheduling

```bash
./target/release/daily_scheduler \
  --printer "profile=profiles/p1s.json,source=packed.3mf" \
  --output-schedule schedule.csv
```

| Flag | Default | Meaning |
| --- | --- | --- |
| `--printer` | — | repeatable; `profile=`, `source=` required, plus optional `name=`, `prep-min=`, `prep-sweep=a:b:c`, `plates-3mf=<path>`, `change-s=<s>` (real filament change duration for this printer, 0–600; implies the AMS correction for it) |
| `--output-schedule` | — | required; path to write the resolved per-printer job sequence as CSV |
| `--output-report` | off | optional path for the full benchmarks/sensitivity/schedule JSON dump |
| `--turnaround-min` | `10` | dead time between jobs |
| `--bench-mode` | `model` | forecast every batch; `adaptive` and `full` are offline CLI modes which invoke a slicer |
| `--reuse-benchmarks` | off | reuse prior slice timings from `--output-report` instead of re-slicing |
| `--ams-correction` | off | add `changes × (real − slicer-assumed change time)` to every benchmark, using the profile's `filament_change_seconds` (or `change-s=`); reused rows are re-corrected, but reports written before change counts existed carry none (a note says so; re-benchmark) |

It forecasts time and material for each prefix of the packed plate, then optimizes a 10:00→10:00 cycle: day jobs plus one overnight job.

Give a `--printer` a `plates-3mf=<path>` to also get that printer's resolved schedule as one multi-plate 3MF: one `<plate>` per distinct batch size in the schedule, each trimmed from `source` by dropping objects from one edge of the existing dense layout (same convention as the internal per-batch benchmarking) rather than re-packing from scratch.

## AMS calibration

Measures the real duration of one filament change on your printer, for `--change-seconds` / `change-s=`.

```bash
./target/release/ams_calibration --template my_project.3mf --profile profiles/bambu_a2l.json \
  --variant normal --out-dir calib/
```

| Flag | Default | Meaning |
| --- | --- | --- |
| `--template` | — | any project 3MF for that printer with at least two filaments; the test inherits its printer, process, filaments and AMS type |
| `--profile` | — | printer profile JSON (`profiles/`) |
| `--variant` | — | `normal` (10 changes, about ±12 s) or `perfectionist` (30 changes, about ±4 s) |
| `--out-dir` | — | where to write the results |

Writes `calib_A.3mf` (a 20 × 20 mm cube in filament 1, no changes), `calib_B.3mf` (the same cube with exactly that many changes), `instructions.md` (in Russian, for the operator) and `calibration.json` (`variant`, `changes_expected`, `changes_sliced`, `estimate_a_s`, `estimate_b_s`, `slicer_change_s`); `slicing/` keeps the slicer runs. Both projects are sliced locally to check the change count and that the prime tower clears the cube. Print A and B, note start/finish clock times, then `extra = ((fact_B − est_B) − (fact_A − est_A)) / changes` and the real change time is `extra + slicer_change_s`.

## License

Copyright (C) 2026 Petr Popov. Goat Packer is free software under the GNU General Public License, version 3 only (GPL-3.0-only), without warranty. This software license does not automatically apply to your models or print jobs. Third-party notices are kept in `THIRD_PARTY.md`; the static Free deployment guide is in `deploy/free/README.md`.
