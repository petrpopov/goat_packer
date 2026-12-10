# goat_packer

*[Русская версия](README.ru.md)*

Packs a mesh into a slicer 3MF project, keeping the original print settings byte-for-byte.

Given a 3MF containing one object, it fits as many copies onto the plate as it can — nesting the
model's whole-model XY silhouette (outer contour and holes), not its bounding box — and writes a
new 3MF with the same profile, filaments, and paint data. Fixed bed exclusions, purge lines, and
the prime tower are reserved automatically.

A second tool schedules a day of printing across several printers.

## Workspace and web application

`crates/packer` is the embeddable engine, `crates/jobs` the file-oriented library, `apps/cli` the command-line tools, and `apps/server` the Axum API and native worker. The CLI and web server **call the same Rust library directly**. Native packing measures enabled Tree Hybrid supports with single-object slicer probes and otherwise uses the support model where possible. Time/material forecasting, schedules and STL templates do not need a slicer. Full-plate G-code verification is an explicit CLI operation. The React/TypeScript client lives in `frontend/`.

```sh
./deploy/dev-portal-api.sh                        # account API + persistent development PostgreSQL (Docker)
# in a second terminal
cd frontend && bun install --frozen-lockfile && bun run dev
```

Open <http://localhost:3007>. [Crate boundaries and embedding](docs/architecture.md) · [Server configuration](apps/server/README.md) · [Frontend and WASM](frontend/README.md) · [Deployment and upgrades](deploy/README.md).

## Build

```bash
cargo build --release -p goat-cli
cargo test --release --workspace --locked
```

Tests are self-contained: real regression contours/STL and small synthetic 3MFs live in
`tests/fixtures/`. No sibling asset directories, symlinks, network, or installed slicer are
needed for the Rust test suite. With dependencies cached, use `cargo test --offline --release --all`.

The packer canonicalizes XY rotation/translation and searches deterministic no-fit maps,
including mixed orientations. The thread count does not change the result. Geometry is
rasterized at `--resolution`; this remains a heuristic, not a proof of globally optimal packing.
Probe footprints with orientation-dependent supports stay locked to their original orientation.
See [algorithm, limitations and reproducible benchmarks](docs/packing-search.md).
The packing core is local-only; the existing colored-3MF workflow still uses the local slicer
configured in the printer profile for probing/final slicing.

## Packing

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
| `--support-source` | `auto` (native) | `auto`: live probes for enabled Tree Hybrid or on model refusal; `model`: predictions only; `probe`: always measure; `offline`: optional matching measurements or the model, never a slicer |
| `--export-probes` | off | on a native Hybrid `probe` run, write a **single-object** input 3MF with reusable observations; `--probe-library DIR` optionally installs them for the original file too |
| `--cache-dir` | off | keeps the support probes between runs (key: meshes, paint, project settings, slicer binary, rotation); a hit runs no slicer |
| `--verify` | off | slice the assembled plate and check it (support contacts, GUI rules, bed, tower); learns once and repacks, leftovers are fatal. `--finish-state` implies it; a time window alone does not |
| `--finish-state` | — | verify the plate of a saved `<output>.state.json` without packing again |
| `--clearance` | `0.7` | gap between objects, mm |
| `--resolutions` | `0.25,0.2` (`fast`: `0.25`) | raster ladder, mm: packed coarse, then finer; a finer level wins only with more copies. `--resolution X` = just `X` |
| `--attempts` | `16000` | deterministic search effort; stops when the finite strategy portfolio is exhausted |
| `--layout` | `dense` | `dense`: every packing method, the most copies (edges filled off the lattice where that fits more); `grid`: regular rows and lattices only, faster |
| `--prefer-regular` | `0` | a regular layout ranks as N copies more than an irregular one |
| `--orientation` | `0` | turn all classes by N degrees; `auto` ranks a 5° grid geometrically and screens up to 4 turns with angle-specific supports; `exhaustive` screens the whole grid. Both fully pack 0° and the best screened turn at job precision |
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

The native web worker and CLI both use `--support-source auto`. Upload an ordinary single-object 3MF: for enabled Tree Hybrid the worker slices one copy per rotation class 3–8 times, then packs the measured contours. No calibration or specially prepared file is needed. The browser offers the server for these jobs before the upload. Every output is checked against the packer's geometry. The adjacent state and report record the count, supports, tower, layout and `final_sliced`. Only explicit CLI verification checks the final G-code.

[Bambu Studio 02.09 Tree Hybrid](docs/tree-hybrid.md) is supported without a slicer for automatic trees on the build plate with fixed layer heights. Packing reserves the estimated feet, branches and interfaces; the output keeps `tree_hybrid`. In the optional CLI `offline` mode, pass a one-object `--export-probes` 3MF; the packer reuses the measured contours at matching rotations, not a saved layout.

### Supports and the prime tower

A neighbour's supports may touch an object's first-layer body (a support base may touch, never
overlap, a neighbour's first layer) but keep 0.5 mm from its body above layer 0; silhouettes keep
`--clearance` from each other. The packer picks the tower position inside the range the slicer GUI
keeps for the project (it differs per slicer), and the copy of each rotation class with the most room
around it is the first in the 3MF: the slicer prints one set of supports per class under the first
copy's conditions. With `--verify` the packer slices the plate, checks every layer for supports
touching a foreign body and the GUI rules, learns what it printed on a failure and repacks once.

### Time window

With `--time-window-hours`, the packer evaluates prefixes of the full layout, keeps the largest one that fits **by estimate**, validates it and writes the project. Corrected seconds = `(estimate + changes × (real − assumed change time) + preparation) × (1 + margin)`. The default estimate uses layer geometry, flow and speeds, inter-object moves and plate-level tool changes. Allow for heating and startup with `--prep-min`. The job fails if even one copy does not fit. `time.source` is `model`; only an explicit offline `--verify` uses slice measurements (`slice`).

An independent exact-geometry check on any output: `./target/release/verify_outputs <stl>
<placements.json> <packed.3mf>` (minimum gap, edge margin, purge-line gap, keepouts, transforms,
ZIP CRC). It measures gaps between the objects' mesh silhouettes, not `--support-overlap-mm`
(printed supports): support overlap is verified only by the packer's own checks.

## Nozzle clean

`--nozzle-clean from-z=6.6` injects a periodic nozzle-wipe macro into the packed project's
Layer Change G-code: every layer from a given height (`from-z=H[,every=N]`) or every N layers
for the whole print (`global[,every=N]`; `every` defaults to 10 for `global`, 1 for `from-z`).
The wipe moves come from the printer profile (`nozzle_clean_gcode`): raw G1 moves to the back
chute on P1/X1 (no G150.x firmware macros there), native `G150.3` + `G150.1` on A2/P2/H2.
A profile without that field (Snapmaker) fails with an explicit error. Useful wherever white
prints on top of red: on Goat 3 that zone is z 6.6–8.6 mm, so `from-z=6.6` cleans exactly it.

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

Give a `--printer` a `plates-3mf=<path>` to also get that printer's resolved schedule as one
multi-plate 3MF: one `<plate>` per distinct batch size in the schedule, each trimmed from `source`
by dropping objects from one edge of the existing dense layout (same convention as the internal
per-batch benchmarking) rather than re-packing from scratch.

## AMS calibration

Measures the real duration of one filament change on your printer, for `--change-seconds` /
`change-s=`.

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

Writes `calib_A.3mf` (a 20 × 20 mm cube in filament 1, no changes), `calib_B.3mf` (the same cube
with exactly that many changes), `instructions.md` (Russian, for the operator) and
`calibration.json` (`variant`, `changes_expected`, `changes_sliced`, `estimate_a_s`,
`estimate_b_s`, `slicer_change_s`); `slicing/` keeps the slicer runs. Both projects are sliced
locally to check the change count and that the prime tower clears the cube. Print A and B,
note start/finish clock times, then `extra = ((fact_B − est_B) − (fact_A − est_A)) / changes`
and the real change time is `extra + slicer_change_s`.
