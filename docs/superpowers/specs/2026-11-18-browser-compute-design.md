# Browser compute: packing on the user's machine (design, 2026-11-18)

Goal: a pack job can run in the user's browser (WASM build of the packer) instead of the server.
The user's model never leaves the browser; the server is not loaded and there is no queue. The
user picks where to compute; the UI recommends one side from HONEST measured estimates.

## Decisions (owner, 2026-11-18)

- Browser mode runs the slicer-free path only: support model (`--support-source model`) + pack +
  `PackPlan::validate` + assembly. Probes, `--verify`, the time window and the scheduler stay on
  the server (they slice). A project the model refuses (`SupportError::Unsupported`) is offered
  the server.
- STL jobs work in the browser too: STL -> 3MF without a slicer, from per-(printer x slicer)
  TEMPLATE projects (below). The same code can replace the slicer export on the server.
- Mobile and weak machines are not offered local compute. The gate is the measured benchmark and
  available memory, never the User-Agent.
- Local jobs live only in the browser (IndexedDB / localStorage), labelled «посчитано на вашем
  компьютере, ссылкой не поделиться». They never appear in «Мои задачи» and get no `/pack/<id>`.
- No telemetry. The local run writes the same event log as `GOAT_LOG_FORMAT=json`; the user can
  download it and attach it to a question.
- Printer profiles still come from the server (`/profiles`): not user data.
- Shipping the algorithm as WASM to the client is accepted.

## Honest comparison

Core counts are not speed: rayon parallelizes independent families only (P1S fast, native,
2 threads 30 s vs 8 threads 14 s: 2.1x for 4x threads), WASM is slower than native by an unknown
factor (spike measures it), the browser exposes no clock speed (`hardwareConcurrency` = logical
cores, possibly coarsened; `deviceMemory` = Chromium only, capped at 8).

- A calibration kernel: a fixed slice of the real pipeline (part of a support descent + one
  0.25 mm pack of a fixture), 2-3 s. The browser runs it in WASM at N workers once and caches the
  score; each server worker runs the same kernel natively at start and publishes it with
  `worker_nodes.cpu_limit` (live values only; never hardcode server CPUs).
- Server estimate = queue wait (position x median job time from the stage history) + compute
  time. Local estimate = server compute time x (local kernel time / server kernel time), no queue.
- The UI shows both as ranges, recommends the faster one and says so plainly when they are close.

## STL -> 3MF without a slicer

The slicer export does three things: the FULL `project_settings.config` (presets only hold diffs;
~600 keys come from defaults compiled into the slicer, so we cannot rebuild them), the service
files (`model_settings.config`, `plate_*.json`, `Application`), and the mesh. Templates:

- CI exports one tiny-cube project per catalog (printer x slicer) with the existing
  `source_project` (a `printer_catalog` step). No user data; served as static files with the
  profiles.
- Browser (and server): the template's mesh replaced by the STL, `model_settings.config` updated,
  then `place_build_item` and `stamp_project` as today. Custom bed: the "Custom Printer" template
  with `printable_area`/`printable_height` patched like `custom_presets`.
- Proof: one STL through the CLI export and through the template: `project_settings` byte-equal,
  mesh vertices within tolerance, packer placements byte-equal. The owner opens a template project
  in Bambu Studio 02.09 and Snapmaker Orca 2.4 (the GUI preset loader is the risk, see
  `different_settings_to_system`; a CLI slice proves nothing here). Open: thumbnails and the
  mesh-dependent bbox in `plate_*.json`.

## Engineering blockers

- The pipeline lives in `src/bin/colored_3mf_packer` with paths and files: move it to the library
  as bytes in -> bytes out (3MF + report), cache behind a trait (disk for the CLI, OPFS/IndexedDB
  in the browser), the slicer steps behind a cargo feature. The CLI stays byte-identical.
- `std::time::Instant` panics on `wasm32-unknown-unknown` (8 library files): `web-time`.
- Threads: `wasm-bindgen-rayon` (nightly, `+atomics`, build-std) or `wasm32-unknown-emscripten`
  (pthreads). Both need SharedArrayBuffer = cross-origin isolation: COOP `same-origin` + COEP
  `require-corp` in `deploy/nginx.conf` (fonts are self-hosted).
- The compute runs in a Web Worker (the main thread cannot block).
- Memory: native peak ~1.1-1.3 GB; wasm32 caps at 4 GB and shared memory declares its maximum.
- Allocator: i_overlay is 54 % of CPU and allocation-heavy; dlmalloc's global lock may eat the
  thread gain. Candidates: emscripten's `-sMALLOC=mimalloc`, a per-thread arena over talc/rlsf,
  fewer allocations in `soi::grow_through` / `union_many`.

## Spike (branch `wasm-spike`): go / no-go

1. The CLI compiled for `wasm32-wasip1-threads` and run in wasmtime on the P1S/U1/A2L fixtures at
   1/2/8 threads: the WASM overhead, thread scaling and allocator effect without any refactor.
2. The core in a browser worker (Chrome, Firefox) at 2/8/16 workers: time, peak memory.
3. Placements byte-identical to native at the same inputs.

No-go if WASM is more than ~2.5x slower than native at equal threads after the allocator work, or
peak memory does not fit desktop browsers.

## Spike results, step 1 (2026-11-18, Apple M3 Max, fresh cache, precise)

The unchanged CLI built for `wasm32-wasip1-threads` (mimalloc gated off WASM; linked with
`--max-memory=4294967296 -zstack-size=8388608`, `RUST_MIN_STACK=8388608`) and run in Node 24 (V8,
the Chrome engine) with a ~50-line `worker_threads` runner for `wasi thread-spawn`
(`/tmp/wasmspike/run.mjs`, not in the repo). Placements byte-identical to native in every run.

Gotchas found:
- WASM thread stacks live in linear memory with no guard page: the default WASI stacks overflowed
  silently (out-of-bounds trap); 8 MiB main and worker stacks fixed it.
- wasi-libc's `malloc` raced under concurrent allocation from 2+ threads (out-of-bounds traps,
  reproduced in a 15-line program; a spin lock around it cures it).
- One global allocator lock kills scaling (U1: 98 / 66 / 57 / 95 s at 1 / 2 / 4 / 8 threads; 8
  threads slower than 2). A per-thread cache of blocks up to 64 KiB in front of it
  (`src/bin/colored_3mf_packer/wasm_alloc.rs`, `--cfg goat_cached_alloc`) restores it.

Wall time, native (mimalloc) vs WASM (per-thread cache, `+simd128`), peak RSS of the process:

| case | threads | native | WASM | ratio | RSS native / WASM (Node) |
|---|---|---|---|---|---|
| U1 (49) | 1 | 62.9 s | 94.0 s | 1.49 | 237 / 357 MiB |
| U1 | 2 | 34.6 s | 51.7 s | 1.49 | 376 / 490 MiB |
| U1 | 8 | 13.8 s | 22.0 s | 1.59 | 527 / 595 MiB |
| P1S (43) | 2 | 65.1 s | 107.0 s | 1.64 | 1081 / 1220 MiB |
| P1S | 8 | 27.2 s | 49.4 s | 1.82 | 1230 / 1327 MiB |
| A2L (72) | 2 | 61.9 s | 102.6 s | 1.66 | 1074 / 1218 MiB |
| A2L | 8 | 23.6 s | 48.1 s | 2.04 | 1223 / 1334 MiB |

Verdict: GO. WASM costs 1.5-2.0x at equal threads (below the 2.5x no-go line); a machine with 8
threads in the browser beats 2 native threads (P1S 49 vs 65 s, A2L 48 vs 62 s, U1 22 vs 35 s).
Memory ~1.2-1.3 GB fits desktop browsers. Open: the remaining gap grows with threads (the
allocator's global path still serializes refills of large blocks), browser workers and
cross-origin isolation (step 2).

## Spike results, step 2 (2026-11-18): the same binary in Chrome and Firefox

No refactor needed: the `wasm32-wasip1-threads` CLI runs in the browser as is. JS side
(`/tmp/wasmspike/web`, ~400 lines, to be moved into the webapp):
- a WASI "kernel" worker: in-memory file system and ONE fd table for every wasm thread (the
  rotation classes write the cache from rayon threads, so per-thread file tables would not do);
  threads call in over a SharedArrayBuffer channel (`Atomics.wait`), the kernel reads and writes
  the shared wasm memory directly; stdout/stderr stream to the page (the `GOAT_LOG_FORMAT=json`
  progress events and the downloadable log come for free);
- a pool of thread workers booted ahead of time (a worker cannot start while its creator blocks,
  emscripten does the same); `wasi thread-spawn` claims a pool slot;
- the page serves COOP `same-origin` + COEP `require-corp` (`crossOriginIsolated` true).

Headless Chrome and Firefox on the same M3 Max, fresh in-memory cache, precise; placements
byte-identical to native in all 12 runs, no traps; memory = wasm heap at exit:

| case | threads | native | Chrome | Firefox | wasm heap |
|---|---|---|---|---|---|
| U1 (49) | 2 | 34.6 s | 48.9 s (1.41x) | 54.3 s (1.57x) | 455 MiB |
| U1 | 8 | 13.8 s | 20.6 s (1.49x) | 22.2 s (1.61x) | 521-526 MiB |
| P1S (43) | 2 | 65.1 s | 99.1 s (1.52x) | 105.8 s (1.63x) | 1146-1148 MiB |
| P1S | 8 | 27.2 s | 42.5 s (1.56x) | 45.7 s (1.68x) | 1248-1265 MiB |
| A2L (72) | 2 | 61.9 s | 91.1 s (1.47x) | 97.8 s (1.58x) | 1146-1149 MiB |
| A2L | 8 | 23.6 s | 41.0 s (1.74x) | 36.9 s (1.56x) | 1266-1270 MiB |

Safari 26 (same machine, visible window): U1 t2 48.0 s, U1 t8 20.4 s, P1S t8 40.9 s, all
byte-identical; it reports `hardwareConcurrency` 8 on the 14-core machine (capped), so the core
count cannot rank machines: the calibration kernel decides.

Architecture decision: ship the CLI as a WASI binary plus the JS kernel; no library extraction,
no wasm-bindgen, no nightly. The browser job = the same argv as a server job; inputs and the cache
live in the kernel's file system (cache persisted to OPFS/IndexedDB between jobs). Open: Safari
(no headless run yet), the per-thread allocator as production code (now spike code in the bin).

## STL -> 3MF from a template, prototype (2026-11-18)

`src/stl_project.rs` + `source_project --template <cube export>` (no presets, no slicer call; the
bed comes from the template's settings). Bambu Studio 02.09, P1S, `tests/fixtures/goat4_v2.stl`:
- `project_settings.config` of the cube export and the goat export are byte-identical (the
  settings do not depend on the mesh): the premise holds.
- The object model built from the cube template is byte-identical to the slicer's export
  (23 449 of 23 449 lines: vertices deduplicated in first-appearance order, minus the bounding-box
  centre, `%.9g`); `3dmodel.model` and `model_settings.config` differ only in the part UUID
  (the template's) and the build item's rotation: the slicer's `--arrange 1` turned the goat (item rotation
  cos -0.970, sin 0.244), the template keeps the STL's own orientation (a behaviour change to accept).
- With the slicer's rotation copied into the template project, `colored_3mf_packer` (P1S,
  8 threads) returns byte-identical placements and an equal plan (18 copies).
- Gotcha: Bambu's CLI refuses a tiny binary STL whose coordinates are round numbers ("Loading of
  a model file failed"): its ASCII sniffing reads the bytes of 0.0/10.0 as text. Template cubes
  use non-round sizes (10.0371 mm at 1.2913).

GUI: the owner opened the template project (`tpl_goat.3mf`, P1S) in Bambu Studio 02.09 with no
complaint (2026-11-18).

Open: Orca templates (the local OrcaSlicer 2.5.1 ships packed presets, `source_project` needs
the 2.4.2 tree of the runner image) and their Snapmaker Orca 2.4 GUI check, thumbnails (still the cube's), the custom bed template.

## Calibration workload (`colored_3mf_packer --benchmark`, 2026-11-18)

Synthetic, no slicer settings or models: i_overlay unions/offsets/differences in rayon (76 %)
and raster packs (24 %), with ~10 % serial work so it scales like a job (native 3.06 / 1.69 /
1.01 / 0.67 s at 1 / 2 / 4 / 8 threads: x1.82, x3.04, x4.59 against U1's x1.82, x3.08, x4.56).
In Chrome 3.41 / 1.86 / 0.79 s at 1 / 2 / 8: WASM/native 1.11 / 1.10 / 1.19, while real Chrome
jobs run 1.41-1.74x native. The workload under-counts the WASM penalty by a steady factor
(job ratio / workload ratio: 1.25-1.46, mean 1.34 over U1/P1S/A2L at 2 and 8 threads), so:

    local job ≈ server job × (local workload s / server workload s) × 1.35   (range ±15 %)
    server job = median of the profile's last successful PACK jobs (>= 5), else
                 server workload s × typical job/workload ratio (precise 30, fast 15; U1/P1S/A2L
                 precise at 2 threads native: 20.5 / 38.6 / 36.7)

The server runs the workload natively at worker start (same image and `RAYON_NUM_THREADS` as its
jobs) and publishes it; the browser runs it once (WASM, `navigator.hardwareConcurrency` workers,
cached; «Перемерить» reruns).

## Implementation phases

1. Rust: `--benchmark`, WASM allocator, `deploy/build-wasm.sh` (done).
2. Backend: worker workload at start (`worker_nodes.benchmark_seconds`), a session endpoint with
   the server side of the estimate (threads per job, workload seconds, queue, median job time
   per profile), raw catalog profile JSON for the packer's `--profile`; gateway headers: COOP
   `same-origin`, COEP `require-corp`, CSP `script-src 'self' 'wasm-unsafe-eval'` (+ vite dev).
3. Frontend runtime: the WASI kernel and thread pool (from the spike) as TypeScript, the job
   argv (port of the PACK branch of `CliCommands.kt`), progress from the packer's JSON events
   (port of the needed part of `ProgressTracker.kt`), local jobs in IndexedDB, cache in IndexedDB.
4. Frontend flow: printer detection from the 3MF in the browser (port of `OrcaBed` +
   `ProfileService.detect`), upload only on «Упаковать на сервере», the «Где считать» block per
   the approved mockup (`2026-11-18-compute-place-mockup.html`), local section of «Мои задачи».
5. STL and custom beds locally: needs the template projects from CI (later); until then they
   are server-only with a one-line reason.

## Status (2026-11-18)

Phases 1-4 done on `wasm-spike`. End-to-end (vite in server mode against a mock `/api/v2`, headless
Chrome and Firefox via puppeteer): P1S packed in the browser in 36.1 s (43 copies, Chrome estimate
31-44 s, Firefox 40-55 s: its workload runs slower than its jobs), the file never left the browser
(no upload requests), progress, result note, download and the local section of «Мои задачи» work.
Not yet run: the worker benchmark in the runner image and the gateway headers in the real stack.
Phase 5 (STL and custom beds locally) waits for the CI template projects.
