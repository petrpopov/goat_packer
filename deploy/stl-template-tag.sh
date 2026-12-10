#!/bin/sh
# Data artifact key: catalogue, seed conversion, pinned vendor builds. Web-only code changes
# must not export all printers again. Bump this recipe if a transitive exporter input changes.
set -eu
cd "$(dirname "$0")/.."
export LC_ALL=C
key=$(cat profiles/*.json deploy/slicers.env deploy/Dockerfile.templates deploy/Dockerfile.slicer \
  deploy/runner/slicer.sh deploy/build-stl-templates.sh deploy/build-slicer-base.sh Cargo.lock apps/cli/src/bin/stl_templates.rs \
  crates/jobs/src/source.rs crates/packer/src/stl_project.rs crates/packer/src/orca_project*.rs \
  crates/packer/src/orca_presets*.rs | sha256sum | cut -c1-16)
printf 'goat-stl-templates:%s\n' "$key"
