#!/bin/sh
# Ensure the pinned local image exists; print only its tag to stdout. Shared by probes and STL template export.
set -eu
cd "$(dirname "$0")/.."
# shellcheck source=deploy/slicers.env
. deploy/slicers.env
cache=${SLICER_CACHE:-$HOME/.cache/goat-packer/slicers}
mkdir -p "$cache"
build() { docker build --platform linux/amd64 --build-arg APT_MIRROR="${APT_MIRROR:-}" "$@" .; }

# Скачать в кэш и проверить SHA256; битый или чужой файл не используется.
fetch() { # <file> <url> <sha256>
  if [ -f "$cache/$1" ] && echo "$3  $cache/$1" | sha256sum -c - >/dev/null 2>&1; then return; fi
  curl -fL --retry 3 -o "$cache/$1.part" "$2"
  echo "$3  $cache/$1.part" | sha256sum -c -
  mv "$cache/$1.part" "$cache/$1"
}

# Тег базы включает хэш её рецепта: правка любого из этих файлов пересобирает базу и без смены версии слайсера.
recipe=$(cat deploy/Dockerfile.slicer deploy/runner/slicer.sh deploy/apt-mirror.sh | sha256sum | cut -c1-8)

kind=${1:?usage: build-slicer-base.sh bambu|orca}
case $kind in
  bambu) v=$BAMBU_VERSION url=$BAMBU_URL sha=$BAMBU_SHA256 off=$BAMBU_SQUASHFS_OFFSET ;;
  orca)  v=$ORCA_VERSION url=$ORCA_URL sha=$ORCA_SHA256 off=$ORCA_SQUASHFS_OFFSET ;;
  *) echo "Unknown slicer: $kind" >&2; exit 1 ;;
esac
base=goat-packer-slicer-$kind:$v-$recipe
if ! docker image inspect "$base" >/dev/null 2>&1; then
  file=$kind-$v.AppImage
  fetch "$file" "$url" "$sha" >&2
  build -f deploy/Dockerfile.slicer --build-context slicer="$cache" --build-arg SLICER_FILE="$file" \
    --build-arg SLICER_SHA256="$sha" --build-arg SQUASHFS_OFFSET="$off" -t "$base" >&2
fi
printf '%s\n' "$base"
