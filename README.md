<div align="center">

<a href="https://youtu.be/j8WiTKbJ338"><img src="docs/images/goat-packer.png" width="860" alt="Goat Packer: one model, a full plate, no manual placement"></a>

<h1>Goat Packer</h1>

<p><strong>One model. A full plate. No manual placement.</strong><br>
Contour-aware 2D nesting for batch FDM printing. One part in, an editable 3MF plate out.</p>

<p>English · <a href="README.ru.md">Русский</a></p>

<p><a href="https://goatpacker.top/pack"><strong>Try it free</strong></a> &nbsp; · &nbsp; <a href="https://youtu.be/j8WiTKbJ338"><strong>Watch demo</strong></a> &nbsp; · &nbsp; <a href="https://goatpacker.top/printers"><strong>Printer directory</strong></a></p>

</div>

**Auto Arrange** is the automatic placement tool built into 3D printing slicers. It often leaves gaps between irregular parts. Goat Packer rotates copies to fit a protrusion on one part into a recess on another.

I built it to print batches of keychains and Christmas ornaments. On my Snapmaker U1, manual placement fit **44 goats**; Goat Packer fit **52** on the same plate (**+18%**).

*Measured on real test models (e.g., 44 → 52, +18% on Snapmaker U1); actual gain depends on part shape, supports, and clearances and is not guaranteed for every model.*

- Checks contours at different heights, supports, clearances and the prime tower.
- Preserves colors, modifiers and filament assignments in the 3MF project.
- Estimates print time and material use. Plans daytime and overnight batches.

## Visual proof

| Angle-aware nesting | Packed plate (44 → 52, +18%) | Real printed Snapmaker U1 plate |
| --- | --- | --- |
| ![Contour-aware angle nesting diagram](docs/images/angles-diagram.png) | ![Goat Packer 44 to 52 plate comparison](docs/images/goat-packer.png) | ![Real printed full build plate inside Snapmaker U1](docs/images/printed-plate.jpg) |

## What’s included

| Component | Use it for |
| --- | --- |
| [Web app](https://goatpacker.top/pack) | Pack STL and 3MF files locally with WebAssembly. No sign-up or model uploads. |
| [Command-line tools](docs/usage.md) | Pack plates, verify layouts and schedule batches from a terminal or script. |
| [Rust library](crates/packer) | Embed the packing engine in your own application. |
| [Self-hosted server](deploy/README.md) | Run background jobs, test slices and multi-printer schedules. |

The browser edition includes [197 printer profiles](https://goatpacker.top/printers). I’ve tested the Snapmaker U1, Bambu Lab A2L and P1S extensively in production. Check the slice preview before printing.

## Build and run

### CLI

Install Rust. From the repository root, run these commands with your own 3MF and printer profile:

```sh
cargo build --release --locked -p goat-cli
./target/release/colored_3mf_packer --source input.3mf --profile profiles/snapmaker_u1.json --output packed.3mf
```

### Local web app

Requires Rust and Bun. Run the two commands in separate terminals — no account or database needed:

```sh
# terminal 1
GOAT_MODE=local cargo run --release --locked -p goat-server
```

```sh
# terminal 2
cd frontend && bun install --frozen-lockfile && VITE_SERVER_MODE=false bun run dev
```

Open <http://localhost:3007/pack>. This runs the native engine through a loopback API.

---

[Usage and parameters](docs/usage.md) · [Architecture](docs/architecture.md) · [GPL-3.0-only](LICENSE)
