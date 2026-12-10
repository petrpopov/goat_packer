# Code layout and dependency direction

```text
frontend/ (TypeScript/React, HTTP) ──► apps/server (goat-server)
                                          │
apps/cli (goat-cli, including WASI) ──────┤
                                          ▼
                                crates/jobs (goat-jobs)
                                          │
                                          ▼
                               crates/packer (goat_packer)
```

* **`goat_packer`** is the embeddable domain crate: shapes, print envelopes, collision rules, search, validation, 3MF geometry and scheduling primitives. Use `pack::pack` / `pack::refine` when a slicer already has object prints, bed rules and a tower. It has no dependency on the web server, database, CLI or job runner.
* **`goat-jobs`** owns complete file-oriented operations. A caller that has a project on disk can call `goat_jobs::pack::run(goat_jobs::pack::Args::new(input, profile, output))`. Use a caller-owned `work_dir` for concurrent calls. `schedule::run`, `source::run` and `calibration::run` provide the corresponding workflows. They return results/errors rather than exiting the process. The HTTP worker uses automatic single-object probes for enabled Tree Hybrid and on model refusal, model-based packing otherwise, `print_forecast` for a time window and all schedule prefixes, `source::from_template` for STL and `calibration::run_model` for A/B projects. Packing never requires a previously sliced upload; only the probe path needs an installed or sandboxed slicer.
* **`goat-cli`** owns the installed names (`colored_3mf_packer`, `daily_scheduler`, `source_project`, `ams_calibration`, `printer_catalog`, `verify_outputs`, `nozzle_clean_inject`) and their process-level behaviour. The browser builds the same `colored_3mf_packer` for WASI; native integration does **not** go through WASI or argv.
* **`goat-server`** exposes the loopback and PostgreSQL APIs, storage, job admission and the native worker. It depends on the libraries, not the binaries. Settings come from the request and a trusted printer profile. Packing events are delivered as function calls, not parsed from child-process output.
* **`goat-slicer-sandbox`** is the Linux deployment adapter for support probes, not an algorithm crate. The isolated subprocess is **the external slicer**, never the packer. Only its supervisor can reach the Docker socket. Neither the engine nor the frontend depends on this adapter.

`profiles/` is the production printer catalog. `tests/fixtures/` is shared, self-contained test data; crate tests and core examples live beside their crate. `gcode/` contains user-facing nozzle-clean snippets (not generated output). `deploy/` owns images, CI helpers and smoke tests. `docs/superpowers/` contains dated designs/plans; paths and technology descriptions there refer to their respective revisions. Generated build and job output is not source.
