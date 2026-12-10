#!/bin/sh
# Собирает все образы goat-packer версии в локальный Docker (CI на main вызывает его же).
#   deploy/build-images.sh v0.1.0
# APT_MIRROR (например http://mirror.yandex.ru) — зеркало Debian/Ubuntu для apt внутри сборки; пусто = официальные.
set -eu
version=${1:?usage: deploy/build-images.sh <version>}
cd "$(dirname "$0")/.."
build() { docker build --platform linux/amd64 --build-arg APT_MIRROR="${APT_MIRROR:-}" "$@" .; }
# STL conversion stays data-only; the worker uses a separate sandbox for support probes.
if [ -n "${GOAT_STL_TEMPLATES:-}" ]; then
  templates=$GOAT_STL_TEMPLATES
  test -s "$templates/orca/custom.3mf" || { echo 'missing custom STL template' >&2; exit 1; }
else
  tag=$(sh deploy/stl-template-tag.sh)
  docker image inspect "$tag" >/dev/null 2>&1 || { echo "Missing $tag. Supply GOAT_STL_TEMPLATES or prepare the data once with deploy/build-stl-templates.sh on a build host." >&2; exit 1; }
  templates=docker-image://$tag
fi
for kind in bambu orca; do
  base=$(sh deploy/build-slicer-base.sh "$kind")
  build -f deploy/Dockerfile.runner --build-arg SLICER_IMAGE="$base" -t "goat-packer-runner-$kind:$version"
done
build -f deploy/Dockerfile.backend --target supervisor -t "goat-packer-sandbox:$version"
build -f deploy/Dockerfile.backend --target api -t "goat-packer-api:$version"
build -f deploy/Dockerfile.backend --build-context "stl-templates=$templates" --target worker -t "goat-packer-worker:$version"
build -f deploy/Dockerfile.frontend --build-arg GOAT_VERSION="$version" \
  --build-arg GOAT_COMMIT="$(git rev-parse --short HEAD 2>/dev/null || true)" -t "goat-packer-gateway:$version"
docker image ls --filter "reference=goat-packer-*:$version"
