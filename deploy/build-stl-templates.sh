#!/bin/sh
# Offline release tooling, independent of the web images and live jobs.
set -eu
cd "$(dirname "$0")/.."
tag=$(sh deploy/stl-template-tag.sh)
if docker image inspect "$tag" >/dev/null 2>&1; then echo "Using $tag"; exit 0; fi
bambu=$(sh deploy/build-slicer-base.sh bambu)
orca=$(sh deploy/build-slicer-base.sh orca)
# The final template image contains just 3MF data.
docker build --platform linux/amd64 --build-arg APT_MIRROR="${APT_MIRROR:-}" -f deploy/Dockerfile.templates \
  --build-arg BAMBU_BASE="$bambu" --build-arg ORCA_BASE="$orca" -t "$tag" .
