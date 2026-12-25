#!/usr/bin/env bash
# Runs on the host. No source tree or compiler required.
set -euo pipefail
exec 9>/run/lock/goat-free.lock
flock -n 9 || exit 1
image=$1
[[ $image =~ ^goat-free:[a-z0-9.-]+$ ]]
docker image inspect "$image" >/dev/null
run() {
  docker run -d --name "$1" --restart unless-stopped --pull never \
    --read-only --tmpfs /tmp:rw,noexec,nosuid,nodev,size=16m \
    --cap-drop ALL --security-opt no-new-privileges:true \
    --pids-limit 50 --memory 128m --log-opt max-size=5m --log-opt max-file=2 \
    -p "127.0.0.1:$2:8080" "$image"
}
check() {
  local url=http://127.0.0.1:$1
  curl -fsS --retry 5 --retry-connrefused --retry-delay 1 "$url/health" | grep -qx goat-free &&
  curl -fsS "$url/pack" | grep '<div id="root"' >/dev/null &&
  curl -fsS "$url/robots.txt" | grep -q '^Sitemap: ' &&
  curl -fsS "$url/sitemap.xml" | grep -q '/printers</loc>' &&
  curl -fsS "$url/jobs" | grep -q 'noindex' &&
  [[ $(curl -s -o /dev/null -w '%{http_code}' "$url/not-a-page") == 404 ]] &&
  curl -fsSI "$url/wasm/packer.wasm" | grep -qi 'content-type: application/wasm' &&
  curl -fsSI "$url/free/schedule.wasm" | grep -qi 'content-type: application/wasm' &&
  curl -fsSI "$url/free/single.wasm" | grep -qi 'content-type: application/wasm' &&
  curl -fsS "$url/free/catalog.json" -o /dev/null &&
  curl -fsS "$url/showcase/supports/0.webp" -o /dev/null &&
  [[ $(curl -s -o /dev/null -w '%{http_code}' "$url/free/goat-demo-supports.3mf") == 404 ]] &&
  curl -fsS "$url/free/schedule-sample.3mf" -o /dev/null &&
  curl -fsS "$url/free/goat-tag.3mf" -o /dev/null
}
docker rm -f goat-free-check >/dev/null 2>&1 || true
run goat-free-check 18081
trap 'docker rm -f goat-free-check >/dev/null 2>&1 || true' EXIT
check 18081
if docker inspect goat-free >/dev/null 2>&1; then
  old=$(docker inspect -f '{{.Config.Image}}' goat-free-previous 2>/dev/null || true)
  docker rm -f goat-free-previous >/dev/null 2>&1 || true
  docker update --restart=no goat-free >/dev/null
  docker stop goat-free
  docker rename goat-free goat-free-previous
fi
if ! run goat-free 18080 || ! check 18080; then
  docker logs --tail 10 goat-free || true
  docker rm -f goat-free || true
  docker rename goat-free-previous goat-free && docker update --restart=unless-stopped goat-free && docker start goat-free
  exit 1
fi
if [[ ${old:-} == goat-free:* && $old != "$image" ]]; then
  docker image rm "$old" || true
fi
