// A user-installed library contains observations, never a layout. The Rust
// reader rechecks the full archive identity, slicer, settings and geometry
// before any observations can be used. File names never become WASI paths.
export const LIBRARY_LIMIT = 32 * 1024 ** 2;
const KEY = /^hybrid-[0-9a-f]{64}\.json$/;
export const isMeasurementKey = (name: IDBValidKey) => typeof name === 'string' && KEY.test(name);

// Reject broken files before replacing the old library. Project-specific
// limits (e.g. number and height of bands) remain the Rust reader's job.
function loops(value: unknown): boolean {
  return (
    Array.isArray(value) &&
    value.every(
      (ring) =>
        Array.isArray(ring) &&
        ring.length >= 4 &&
        ring.every((p) => Number.isFinite(p?.x) && Number.isFinite(p?.y)) &&
        ring[0].x === ring.at(-1).x &&
        ring[0].y === ring.at(-1).y
    )
  );
}

function validTower(value: unknown): boolean {
  if (value === undefined) return true;
  return (
    Array.isArray(value) &&
    value.every((line, i) => {
      const box = line?.extent;
      return (
        Number.isSafeInteger(line?.layer) &&
        line.layer > 0 &&
        Number.isFinite(line.z_bottom) &&
        Number.isFinite(line.z) &&
        line.z_bottom >= 0 &&
        line.z > line.z_bottom &&
        (i === 0 || (line.layer > value[i - 1].layer && line.z > value[i - 1].z)) &&
        [box?.min_x, box?.max_x, box?.min_y, box?.max_y].every(Number.isFinite) &&
        box.min_x < box.max_x &&
        box.min_y < box.max_y
      );
    })
  );
}

export function parseMeasurements(text: string): Record<string, Uint8Array> {
  const input = JSON.parse(text);
  const items = Array.isArray(input) ? input : [input];
  const files: Record<string, Uint8Array> = {};
  const encoder = new TextEncoder();
  let total = 0;
  if (!items.length) throw Error('Empty library');
  for (const item of items) {
    const name = `hybrid-${item?.identity}.json`;
    if (
      item?.version !== 1 ||
      typeof item.identity !== 'string' ||
      !KEY.test(name) ||
      files[name] ||
      !Array.isArray(item.classes) ||
      item.classes.length < 1 ||
      item.classes.length > 360
    ) {
      throw Error('Invalid or duplicate reference');
    }
    const rotations = new Set<number>();
    for (const c of item.classes) {
      if (
        !Number.isFinite(c?.rotation_deg) ||
        c.rotation_deg < 0 ||
        c.rotation_deg >= 360 ||
        !Number.isInteger(c.runs) ||
        c.runs < 3 ||
        c.runs > 8 ||
        !/^(BambuStudio 02\.09\.\d{2}\.\d{2}|OrcaSlicer 2\.5\.\d{1,2})$/.test(c.producer) ||
        c.producer !== item.classes[0].producer ||
        rotations.has(c.rotation_deg) ||
        !Array.isArray(c.growth_mm2) ||
        c.growth_mm2.length !== c.runs ||
        !c.growth_mm2.every((n: number) => Number.isFinite(n) && n >= 0) ||
        // Same stop rule as probe::is_saturated for this file version.
        c.saturated !== c.growth_mm2.slice(-2).every((n: number) => n < 1) ||
        (!c.saturated && c.runs !== 8) ||
        (c.seconds !== undefined && (!Number.isFinite(c.seconds) || c.seconds < 0)) ||
        (c.cache_key !== undefined && typeof c.cache_key !== 'string') ||
        !validTower(c.tower) ||
        !loops(c.landing) ||
        !c.landing.length ||
        !loops(c.base) ||
        !c.base.length ||
        !Array.isArray(c.above_base) ||
        !Array.isArray(c.interface) ||
        c.above_base.length !== c.interface.length ||
        !c.above_base.every(loops) ||
        !c.above_base.some((band: unknown[]) => band.length > 0) ||
        !c.interface.every(loops)
      ) {
        throw Error('Invalid support observations');
      }
      rotations.add(c.rotation_deg);
    }
    const bytes = encoder.encode(JSON.stringify(item));
    total += bytes.byteLength;
    if (bytes.byteLength > 16 * 1024 ** 2 || total > LIBRARY_LIMIT) throw Error('Oversized library');
    files[name] = bytes;
  }
  return files;
}
