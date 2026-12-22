# Goat Packer — license and third-party material

Copyright (C) 2026 Petr Popov

The original Goat Packer software in this repository is licensed under the
GNU General Public License, version 3 only (SPDX: GPL-3.0-only). This includes
the Rust libraries, command-line tools, server, slicer sandbox adapter, web
client and WebAssembly build of the packer. See [LICENSE](LICENSE) for the
terms, including the warranty disclaimer.

Source: https://github.com/petrpopov/goat_packer

## Separate components

- Rust dependency versions are pinned in Cargo.lock. Use
  `cargo metadata --locked --format-version 1` to inspect package-level
  licenses and source locations. Preserve the applicable license and
  copyright notices when distributing binaries.
- The web app uses React, React DOM, Scheduler, TanStack Query, Zustand,
  Three.js and fflate (MIT), and IBM Plex Sans and JetBrains Mono (SIL OFL 1.1).
  The web build includes their notices in THIRD-PARTY.txt.
- [Bambu Studio](https://github.com/bambulab/BambuStudio),
  [OrcaSlicer](https://github.com/OrcaSlicer/OrcaSlicer) and
  [Snapmaker Orca](https://github.com/Snapmaker/OrcaSlicer) are separate projects.
  Their code, installers, presets, models, templates and other vendor assets
  are not relicensed by Goat Packer. For the versions used to build the
  optional slicer images see deploy/slicers.env. When redistributing those
  images or other vendor files, check the terms and source requirements of
  the specific upstream releases.
- See docs/catalog/README.md for the origins of the printer catalog.
  The G-code examples under gcode/ include references to the community
  “Auto Nozzle Wipe” snippet and printer-specific commands. The license
  of Goat Packer does not grant rights to third-party material. Verify
  provenance and permissions before redistributing those snippets.
- User models, uploaded projects, trademarks and third-party artwork retain
  their respective rights. Running the packer does not assign the project's
  software license to a user's models or print jobs.
