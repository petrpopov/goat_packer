-- Append-only migration: calibration workload of the packer (colored_3mf_packer --benchmark) that a worker runs once
-- at boot under the same CPU limit, RAYON_NUM_THREADS and image as its jobs. The browser compares its own run with
-- it to estimate "this computer vs the server". NULL = not measured (yet, or the run failed).
alter table worker_nodes add column benchmark_seconds double precision, add column benchmark_threads integer;
