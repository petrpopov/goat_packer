# Goat Packer Free · static deployment

[Live app](https://goatpacker.top/pack) · [Full server](../README.md) · [Source and license](../../LICENSE)

The Free image serves only packaged files. It does not contain a packing API, credentials, a slicer, a queue or a database. The browser reads the printer catalog once, selects the requested profile and calculates an editable 3MF in a worker. Source files, outputs and the packer cache are local to the browser. Deleting a job is not the same as clearing the entire site cache. A web host still sees normal HTTP requests and network addresses; review your proxy logs.

## Build locally

From the repository root, install Rust with rustup, Bun, Docker with linux/amd64 image support and Bash. The script uses the two WASI targets and the native server binary **locally**, only to export the validated catalog. It runs a real single-thread sample job plus a no-upload test before packaging the website.

```sh
BUILD_ONLY=1 ./deploy.sh
# Run the resulting static site locally (no SSH or accounts needed):
cd frontend && bun run preview
```

Open <http://localhost:3007/pack>. The files for static hosting are in `frontend/dist`. The app uses root-relative paths, so serve it at the domain root.

The only public models are a flat charm and a packed plate of the same charm. With the catalog and WASM files in place, run `bun sample.mjs` in `frontend/` to generate `goat-tag.3mf` from the synthetic U1 fixture, then `VITE_STANDALONE=true bun test-free.mjs --write-schedule-sample` to regenerate `schedule-sample.3mf` with the real packer. The figurine showcase uses only WebP frames. No private model or Blender installation is needed.

## Deploy an image

1. Set up a Linux amd64 host with Docker Engine, curl, flock, Bash and an HTTPS reverse proxy. Configure your SSH alias with a verified host key, a private key and noninteractive sudo. The default SSH alias is `goat`. The deploy account has privileged execution; do not share its key.
2. Point DNS to the machine. Adapt the [Caddyfile](Caddyfile) to your domain and reload Caddy. Only the proxy listens publicly for HTTP(S). The app binds to loopback port 18080; 18081 is used briefly to check each candidate.
3. Commit and publish the matching source (including these build scripts). From a clean working tree on your build machine, run:

```sh
./deploy.sh
# Other hosts:
GOAT_HOST=my-ssh-alias GOAT_URL=https://example.org ./deploy.sh
```

The script pipes a compressed Docker image over SSH. No registry or server build is involved. It checks the candidate, replaces the running container and tries to restart the previous version if local startup checks fail. It retains one stopped container, `goat-free-previous`. The final external check reports DNS, TLS and proxy failures; it does not revert a healthy local container for a network outage.

## Verify

- Open `/pack?sample=goat`, switch supports on and off, and confirm the figurine preview requests only WebP frames for the model. The retired 3MF URL should return 404.
- Open `/pack?sample=tag`, pack and download the plate. The 3MF should contain multiple copies of the flat charm. Check the slice before printing.
- Try **Schedule print** on a completed plate or open an existing packed single-plate 3MF. The separate `/free/schedule.wasm` worker uses model estimates, not slicing. Verify the CSV and multi-plate output. `frontend/test-wasm-extra.mjs` tests the real STL → plate → schedule pipeline at build time.
- GET `/health` returns `goat-free`, GET `/api/v2/profiles` returns 404, POST is rejected.
- Keep the COOP/COEP and CSP headers in [nginx.conf](nginx.conf). All three WASM files must have MIME type `application/wasm`. On compatible computers the app uses shared memory and multiple threads. Without shared memory, independent workers run separate instances of that same engine: up to two base rotations at once and up to four trials for angle search. Each worker owns its own memory. Setting CPU threads to 1 uses a single worker. The scheduler always runs separately.
- For arbitrary beds, vendor STL templates, slicer probes, automatic calibration and background compute, deploy the [full server stack](../README.md). Free never silently uploads a project.

## Monitoring and opt-in analytics

- [traffic.conf](traffic.conf) sets the trusted reverse proxy, per-IP rates, bursts and **dry run**. Only the local Docker bridge gateway is trusted. Verify that address against the actual bridge before enforcing. Caddy must overwrite or append the real client IP as the last X-Forwarded-For value. Do not expose port 18080 publicly. Inspect aggregate messages with `sudo docker logs --since 1h goat-free 2>&1 | grep '^traffic '`. Counters log a timestamp, request class and limit status, not request paths or IPs. Dry run never blocks a user. Change the configuration and redeploy to adjust thresholds. This is not upstream DDoS mitigation.
- [analytics.env](analytics.env) contains public settings, not an API key. Only the production HTTPS origin enables the consent UI. Self-hosted builds do not send analytics to the project. Adapt the legal pages, host check and nginx CSP before adding your own endpoint. No third-party script runs on the page. A versioned opt-in lasts up to 180 days; rejecting or withdrawing it stops reporting without a reload. Only allowlisted section labels are sent; there is no analytics for legal pages, job IDs, filenames, referrers or URL parameters.

### Optional private packing regression check

On a workstation with a private test corpus, save its manifest as `var/free-regression.json`. Both build-only and public deployments automatically run it unless `GOAT_PACK_CASES` selects another manifest. Add a `"pristine": true` entry for the original single-object 3MF and its required minimum. This rejects embedded measurements and manual angles/widths, does not mount any imported library, requires a cold model prediction, and checks that a selected tower width actually reached the output. A measured test alone cannot protect the default upload path.

To check the newly compiled worker and catalog **before publication**, run `GOAT_PACK_CASES="$PWD/var/cases.json" ./deploy.sh` from the repository root. Use an absolute manifest path; the check runs locally in `frontend/`. A failed case stops the deployment. To test an existing build separately, run `VITE_STANDALONE=true bun bench-packing.mjs ../var/cases.json` from `frontend/`. Keep the manifest and files **outside** `frontend/public/` and `frontend/dist/`. Paths inside it are relative to the manifest. Example:

```json
{
  "measurements": "measurements.json",
  "cases": [
    { "file": "original.3mf", "reference": "previous-plate.3mf", "measured": true },
    { "file": "flat-part.3mf", "minimum": 8 },
    { "file": "flat-part.3mf", "angle": 35, "extraRotationDeg": 60, "minimum": 8 }
  ]
}
```

The optional measurements file is the [local support library](../../docs/usage.md#reusing-measured-tree-supports-in-free). Each case runs the real Free workers twice, with a fresh cache and with that job's cache. The check fails on lost copies, lost measured provenance when requested, inconsistent object counts or a different warm 3MF. The floor is the largest populated plate in the reference, not the sum of all plates. Set `minimum` as well to protect a subsequent improvement. This check is not a substitute for slicing. Do not publish private models or the library.
