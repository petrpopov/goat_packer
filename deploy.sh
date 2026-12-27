#!/usr/bin/env bash
# Build Goat Packer Free on this computer; transfer only an amd64 static web image.
set -euo pipefail
cd "$(dirname "$0")"
host=${GOAT_HOST:-goat}
url=${GOAT_URL:-https://goatpacker.top}
rev=$(git rev-parse --short=12 HEAD)
if [[ ${BUILD_ONLY:-0} != 1 && -n $(git status --porcelain --untracked-files=normal) ]]; then
  echo 'Commit the sources before a public deploy (or set BUILD_ONLY=1).' >&2
  exit 1
fi
image="goat-free:$rev-$(date -u +%Y%m%d%H%M%S)"
mkdir -p var frontend/public/free
ctx=$(mktemp -d var/free-build.XXXXXXXX)
trap 'rm -rf "$ctx"' EXIT
export CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_STRIP=none
cargo run --quiet --locked --release -p goat-server -- export-web-catalog > "$ctx/catalog.json"
mv "$ctx/catalog.json" frontend/public/free/catalog.json
sh deploy/build-wasm.sh frontend/public/wasm
rustup target add wasm32-wasip1
RUSTFLAGS="-C target-feature=+simd128 -C link-arg=--import-memory -C link-arg=--max-memory=4294967296 -C link-arg=-zstack-size=8388608" \
  cargo build --locked --release --target wasm32-wasip1 -p goat-cli --bin colored_3mf_packer --bin daily_scheduler
cp "${CARGO_TARGET_DIR:-target}/wasm32-wasip1/release/daily_scheduler.wasm" frontend/public/free/schedule.wasm
cp "${CARGO_TARGET_DIR:-target}/wasm32-wasip1/release/colored_3mf_packer.wasm" frontend/public/free/single.wasm
(
  cd frontend
  bun install --frozen-lockfile
  bun sample.mjs
  VITE_STANDALONE=true bun test-free.mjs --write-schedule-sample
  VITE_STANDALONE=true bun test-wasm-extra.mjs
  # Optional workstation regression gate. Never copy the corpus or its
  # results into the website, Docker build context or public repository.
  cases=${GOAT_PACK_CASES:-}
  if [[ -z "$cases" && -f ../var/free-regression.json ]]; then
    cases=../var/free-regression.json
  fi
  if [[ -n "$cases" ]]; then
    VITE_STANDALONE=true VITE_SERVER_MODE=false bun bench-packing.mjs "$cases"
  fi
  if [[ "$url" == https://goatpacker.top ]]; then
    set -a
    source ../deploy/free/analytics.env
    set +a
  fi
  VITE_STANDALONE=true VITE_SERVER_MODE=false GOAT_VERSION=Free GOAT_COMMIT="$rev" bun run build
  VITE_STANDALONE=true VITE_SERVER_MODE=false GOAT_COMMIT="$rev" bun prerender.tsx "$url"
)
# Whitelist public artifacts. Never send the repository, env files or private models.
unexpected=$(find frontend/dist -iname '*.3mf' ! -path frontend/dist/free/goat-tag.3mf ! -path frontend/dist/free/schedule-sample.3mf -print)
if [[ -n "$unexpected" ]]; then
  echo "Unexpected 3MF in static build: $unexpected" >&2
  exit 1
fi
mkdir -p "$ctx/site/wasm" "$ctx/site/free" "$ctx/site/showcase/supports"
cp deploy/free/{Dockerfile,nginx.conf,traffic.conf} "$ctx/"
cp docs/images/goat-packer.png "$ctx/site/goat-packer.png"
cp -R frontend/dist/{assets,ru,printers,index.html,pack.html,schedule.html,printers.html,private.html,404.html,robots.txt,sitemap.xml,favicon.svg,icons.svg,LICENSE.txt,THIRD-PARTY.txt} "$ctx/site/"
cp frontend/dist/showcase/{0..35}.webp "$ctx/site/showcase/"
cp frontend/dist/showcase/supports/{0..35}.webp "$ctx/site/showcase/supports/"
for asset in og-image.png apple-touch-icon.png favicon-192.png; do
  if [[ -f "frontend/dist/$asset" ]]; then
    cp "frontend/dist/$asset" "$ctx/site/$asset"
  fi
done
cp frontend/dist/free/{catalog.json,goat-tag.3mf,schedule-sample.3mf,single.wasm,schedule.wasm} "$ctx/site/free/"
cp frontend/dist/wasm/packer.wasm "$ctx/site/wasm/"
find "$ctx/site" -type f \( -name '*.wasm' -o -name 'catalog.json' -o -name '*.js' -o -name '*.css' -o -name '*.svg' \) -exec gzip -9 -k {} +
chmod -R a+rX "$ctx/site"
docker build --platform linux/amd64 --label "org.opencontainers.image.revision=$rev" -t "$image" "$ctx"
if [[ ${BUILD_ONLY:-0} == 1 ]]; then echo "$image"; exit 0; fi
ssh_opts=(-o BatchMode=yes -o StrictHostKeyChecking=yes)
docker save "$image" | gzip -1 | ssh "${ssh_opts[@]}" "$host" 'sudo -n docker load'
ssh "${ssh_opts[@]}" "$host" "sudo -n bash -s -- $image" < deploy/free/activate.sh
curl -fsS --max-time 20 "$url/health" | grep -qx goat-free
curl -fsSI "$url/pack" | grep -qi 'cross-origin-embedder-policy: require-corp'
echo "Ready: $url/pack ($image)"
