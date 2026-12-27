// Nginx serves the stable WASM and catalog paths with a one-day TTL.
// Couple them to the JS worker protocol even across same-version deploys.
export function computeAsset(
  path: string,
  revision = typeof __GOAT_BUILD__ === 'undefined' ? '' : __GOAT_BUILD__.commit
): string {
  return revision ? `${path}?v=${encodeURIComponent(revision)}` : path;
}
