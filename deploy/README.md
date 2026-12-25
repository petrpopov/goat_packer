# Deployment

English · [Русский](README.ru.md)

[License: GPL-3.0-only](../LICENSE) · [GitHub](https://github.com/petrpopov/goat_packer) · [Third-party components](../THIRD_PARTY.md)

For local development, Docker is not required: see [running Axum and Vite](../README.md). Below is the full server stack for x86-64 with Docker Engine/CLI, BuildKit, and Compose. JDK and Gradle are no longer used.

**Free edition only:** see [local build and static container deployment](free/README.md) via `./deploy.sh`. Unlike the full stack below, Free does not run an API, database, object storage, or slicer.

## Build and run

```sh
# Use prebuilt GOAT_STL_TEMPLATES release data, or build once on the build host:
sh deploy/build-stl-templates.sh
sh deploy/build-images.sh dev
# Save environment variables to deploy/.env with mode 600:
# GOAT_VERSION=dev
# DATABASE_PASSWORD=<separate random password>
# S3_SECRET_KEY=<separate random key>
# ADMIN_PASSWORD=<separate random password, at least 12 characters>
docker compose --env-file deploy/.env -f deploy/compose.yml up -d --wait
# Register a separate test account and set SMOKE_LOGIN and SMOKE_PASSWORD.
python3 deploy/smoke.py --url http://127.0.0.1:8088
```

`build-images.sh` builds the application images and two probe runners (Bambu Studio, OrcaSlicer). Slicer base images are cached; if an image is missing, `build-slicer-base.sh` downloads the AppImage and verifies its SHA256 from `slicers.env`. `SLICER_CACHE` sets the download directory. STL templates are separate data: pass `GOAT_STL_TEMPLATES` or prepare the image via `build-stl-templates.sh`. Images stay in local Docker (`pull_policy: never`). A `v*` tag additionally releases the CLI and triggers Dokploy.

## Containers and trust boundaries

| Service | Responsibility and data access |
| --- | --- |
| `gateway` | nginx, TypeScript web app, and WASM; proxies `/api/` and signed GET/HEAD `/goat/`. The only published port |
| `api` | `goat-server` with `GOAT_ROLE=api`: API, accounts, queue, and cleanup; PostgreSQL/S3, **no** Docker or slicers |
| `worker` | Native packing, DB/S3, and STL templates; single-object probes over Unix socket, no Docker access |
| `sandbox` | No network, DB, or S3; the only service with the Docker socket. Each probe runs in a pinned runner without network, with resource limits and only that job's directory |
| `postgres`, `storage` | PostgreSQL 17 and S3-compatible SeaweedFS. Existing persistent volumes `postgres-data` and `object-data` |

Schedules, filament estimates, and print windows are computed without slicing. When upgrading from a version without probes, bring up the entire Compose stack including `sandbox`; do not remove volumes. Full verification slicing remains a separate CLI command (`--verify`).

## Migrating from Kotlin

1. Back up PostgreSQL and object storage. Verify that the previous installation reached Flyway **V9**. Upgrade older installations with the previous application version first.
2. Pause new job submissions and wait for active jobs to finish. Stop the old API and worker **without deleting volumes**. Do not run two generations of workers at the same time.
3. Build the new version, keeping the same Compose project name, volumes, bucket, and S3 keys. Start the new stack. SQLx registers the baseline schema idempotently; table rows, existing bcrypt hashes, object references, and Flyway history are preserved. Passwords created on the new server use Argon2id.
4. Check `/api/v2/health` (`liveWorkers` > 0), existing user login, job history, downloading an old result, and running a new pack job. Then re-enable submissions. To roll back, restore a consistent DB and bucket snapshot and start the old Compose stack with the previous images (Kotlin does not read new Argon2 hashes).

In Dokploy, the source is this repository and `deploy/compose.yml`, and `GOAT_VERSION` sets the tag. Updates run via `deploy/dokploy-deploy.sh`; auto-deploy configuration and keys are not stored in Git. Public-facing installations require HTTPS: `COOKIE_SECURE=true`, `GOAT_PUBLIC_SCHEME=https`, `S3_PUBLIC_ENDPOINT=https://<public-host>`. Set `GOAT_TRUSTED_UPSTREAM` only for a trusted reverse proxy. API and S3 are not exposed separately. For local HTTP, Compose listens on `127.0.0.1:8088` by default.

## Operations

- `WORKER_CPUS` sets threads per job, `WORKER_SLOTS` sets local slots, and `MAX_PARALLEL` sets the initial global limit in the DB (changeable later in the admin panel). Distinct workers must have distinct `WORKER_ID` values. Allocate memory and disk space **per** concurrent job. `EXECUTION_MEMORY_MIB`/`EXECUTION_CPU_BUDGET` limit the worker.
- `JOB_TIMEOUT_SECONDS` defaults to 1800. Native code checks for cancellation between stages and inside long loops. Leases and DB fencing prevent a stale attempt from publishing a result. A lost attempt may be retried once.
- Input reserve is up to 50 MiB, output up to 50 MiB. `STORAGE_LIMIT_BYTES` remains a global cap even when `ADMISSION_LIMITS=false`; disable limits only in a closed installation. Guests see the showcase, but cannot upload a model, start a job, or fetch the WASM core through the gateway. After registration, results are kept until deleted. Session, CSRF, ZIP/XML, quota, and download-permission checks are enforced.
- The packing cache is isolated by owner and model fingerprint. `PROBE_CACHE_ENABLED=false` disables it. Limits: up to 16 entries per model, 16 MiB per entry, 256 MiB per owner, 30-day TTL. The cache is an optimization; losing it does not lose user results.
- `job-scratch` is a working disk, **not** a database or publication directory. After an unclean shutdown, check free space there. Do not delete working directories of a running worker. Back up the DB and object storage together consistently.
- Health checks: `docker compose … ps`, `docker compose … logs --tail 100 api worker`, `python3 deploy/smoke.py --url http://127.0.0.1:8088` (test 3MF → pack → schedule → download; `--pack-only` skips scheduling). Behind a TLS proxy, `--public-origin` and `--files-via` are available. Never run `down -v` on a production installation.

Build versions are checked with `sh deploy/check-pins.sh`; shell scripts are checked with `shellcheck -x deploy/*.sh deploy/runner/slicer.sh`. See [native server parameters](../apps/server/README.md).

## License and release source

Goat Packer is licensed under GPL-3.0-only. Before distributing binaries, including the browser `packer.wasm`, publish the corresponding source code together with the build scripts. For each release, verify that the GitHub link in the UI points to an accessible revision matching the deployed files. When self-hosting a modified version, point `frontend/src/components/ProjectLinks.tsx` to your own repository. Verify `/LICENSE.txt` and `/THIRD-PARTY.txt` via the public gateway. Licenses of external slicers and templates must be verified separately.

## Concurrency and uploads

`MAX_QUEUE` counts both queued and running jobs; one user can run one job at a time. When the queue is full, new files wait in the browser. The UI shows queue position and allows canceling the wait.

File uploads have a separate `UPLOAD_MEMORY_MIB` budget (256 MiB by default across the public service). This is not the worker memory limit. Each active transfer reserves an estimated `16 MiB + 2 × file size`. At the default budget, ten 3 MiB files upload concurrently, while out of ten 50 MiB files two upload immediately and the rest wait. This is an estimate, not an RSS measurement. Do not raise it to the full API memory limit: leave headroom for archive processing, authentication, and other requests.

At most one file per account transfers at a time; additional files wait in the queue. When upgrading, deploy the API and new client together: the client must wait for server admission rather than issuing PUT immediately. Table formats are unchanged.

For supported 3MF files, the "On this computer" mode uses multithreaded WASM and does not occupy a server packing slot. If an external slicer is needed, its container runs separately from the worker: account for combined memory and CPU limits, not just `EXECUTION_MEMORY_MIB`. On an existing DB, the global limit can be changed in the admin panel.
