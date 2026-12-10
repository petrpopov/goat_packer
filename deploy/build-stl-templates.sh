#!/bin/sh
# Offline release tooling, independent of the web images and live jobs.
set -eu
cd "$(dirname "$0")/.."
tag=$(sh deploy/stl-template-tag.sh)
if docker image inspect "$tag" >/dev/null 2>&1; then echo "Using $tag"; exit 0; fi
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

  for kind in bambu orca; do
    case $kind in
      bambu) v=$BAMBU_VERSION url=$BAMBU_URL sha=$BAMBU_SHA256 off=$BAMBU_SQUASHFS_OFFSET ;;
      orca)  v=$ORCA_VERSION url=$ORCA_URL sha=$ORCA_SHA256 off=$ORCA_SQUASHFS_OFFSET ;;
    esac
    base=goat-packer-slicer-$kind:$v-$recipe
    if ! docker image inspect "$base" >/dev/null 2>&1; then
      file=$kind-$v.AppImage
      fetch "$file" "$url" "$sha"
      build -f deploy/Dockerfile.slicer --build-context slicer="$cache" --build-arg SLICER_FILE="$file" \
        --build-arg SLICER_SHA256="$sha" --build-arg SQUASHFS_OFFSET="$off" -t "$base"
    fi
    case $kind in bambu) bambu=$base ;; orca) orca=$base ;; esac
  done
  # These stages are build-time only. The final template image contains just 3MF data.
  build -f deploy/Dockerfile.templates --build-arg BAMBU_BASE="$bambu" --build-arg ORCA_BASE="$orca" -t "$tag"
