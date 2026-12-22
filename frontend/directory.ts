// Build a public, read-only index. Never bundle raw presets, start G-code or local paths.
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

export function printerDirectory(free: boolean) {
  const brands = new Map<string, number>();
  const names = new Set<string>();
  const printers = (free ? ['../profiles', '../profiles/browser'] : ['../profiles']).flatMap((dir) =>
    readdirSync(dir)
      .filter((file) => file.endsWith('.json'))
      .map((file) => {
        const p = JSON.parse(readFileSync(join(dir, file), 'utf8'));
        const name: string = p.printer_name;
        const vendor: string = p.vendor_display || p.vendor;
        if (!vendor || !name || names.has(name.toLowerCase())) throw Error('Invalid printer profile: ' + file);
        names.add(name.toLowerCase());
        brands.set(vendor, (brands.get(vendor) ?? 0) + 1);
        const [x0, y0, x1, y1] = p.printable_area;
        return {
          name,
          vendor,
          width: x1 - x0,
          depth: y1 - y0,
          margin: p.edge_margin_mm,
          exclusions: p.exclusion_rectangles?.length ?? 0,
          purge: p.purge_lines?.length ?? 0,
          round: Boolean(p.printable_polygon),
          preview: p.source?.qualified === false,
          tested: ['snapmaker_u1', 'bambu_a2l', 'bambu_p1s'].includes(p.id),
          path: (dir.endsWith('/browser') ? 'browser/' : '') + file,
        };
      })
  );
  return {
    __PRINTER_BRANDS__: JSON.stringify(Array.from(brands).sort(([a], [b]) => a.localeCompare(b, 'en'))),
    __PRINTER_ROWS__: JSON.stringify(printers),
  };
}
