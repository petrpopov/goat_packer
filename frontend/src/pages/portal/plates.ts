// Snapmaker U1: the same PETG project before and after OrcaSlicer Auto Arrange.
// Only XY/angle transforms and tower footprints are public, not the production 3MF.
import u1 from '../../../../profiles/snapmaker_u1.json';
import { bedSpec } from '@/scene/bed';

function example(id: string, copies: [number, number, number][], tower: [number, number, number, number]) {
  const profile = u1;
  const bed = bedSpec({
    printableArea: profile.printable_area,
    plateOutline: profile.plate_outline,
    edgeMarginMm: profile.edge_margin_mm,
    exclusionRectangles: profile.exclusion_rectangles,
  });
  const cx = (bed.area.x0 + bed.area.x1) / 2;
  const cy = (bed.area.y0 + bed.area.y1) / 2;
  const radius = Math.max(...bed.plate.map(([x, y]) => Math.hypot(x - cx, y - cy)));
  return {
    id,
    name: profile.printer_name,
    bed,
    cx,
    cy,
    scale: 196 / radius,
    copies,
    tower,
    purge: profile.purge_lines,
    rotations: [...new Set(copies.map(([, , a]) => a))],
  };
}
export type PlateExample = ReturnType<typeof example>;
export const plates = [
  example(
    'packed',
    [
      [150.282, 140.05, 185.0],
      [119.718, 155.2, 5.0],
      [89.032, 25.55, 185.0],
      [215.032, 31.05, 185.0],
      [58.468, 44.7, 5.0],
      [184.718, 45.45, 5.0],
      [120.282, 45.3, 185.0],
      [246.782, 49.8, 185.0],
      [89.718, 61.95, 5.0],
      [24.718, 60.45, 5.0],
      [216.218, 65.2, 5.0],
      [152.032, 65.8, 185.0],
      [121.718, 80.2, 5.0],
      [57.282, 82.05, 185.0],
      [246.782, 85.8, 185.0],
      [183.282, 85.05, 185.0],
      [26.718, 98.7, 5.0],
      [152.718, 100.2, 5.0],
      [89.282, 100.3, 185.0],
      [213.282, 104.8, 185.0],
      [58.718, 116.45, 5.0],
      [182.718, 119.95, 5.0],
      [120.282, 120.3, 185.0],
      [246.032, 122.3, 185.0],
      [89.718, 135.2, 5.0],
      [215.468, 139.2, 5.0],
      [27.782, 25.3, 185.0],
      [154.718, 26.7, 5.0],
      [57.282, 155.3, 185.0],
      [246.782, 159.05, 185.0],
      [181.782, 158.3, 185.0],
      [24.718, 171.2, 5.0],
      [150.968, 174.45, 5.0],
      [87.282, 175.3, 185.0],
      [213.032, 176.8, 185.0],
      [56.968, 189.7, 5.0],
      [182.468, 192.7, 5.0],
      [118.282, 194.3, 185.0],
      [245.532, 195.3, 185.0],
      [87.718, 209.7, 5.0],
      [214.718, 210.95, 5.0],
      [149.782, 212.55, 185.0],
      [118.468, 229.2, 5.0],
      [55.282, 229.8, 185.0],
      [244.718, 229.7, 5.0],
      [181.532, 230.55, 185.0],
      [24.718, 246.7, 5.0],
      [150.968, 246.7, 5.0],
      [86.032, 249.3, 185.0],
      [212.282, 249.8, 185.0],
      [26.282, 136.55, 185.0],
      [24.718, 208.95, 5.0],
    ],
    [244.5, 6.26, 20.7, 14.4]
  ),
  example(
    'auto',
    [
      [213.924, 33.736, 43.452],
      [213.924, 84.892, 43.452],
      [160.158, 33.736, 43.452],
      [160.158, 84.892, 43.452],
      [213.924, 136.048, 43.452],
      [160.158, 136.048, 43.452],
      [106.391, 84.892, 43.452],
      [106.391, 136.048, 43.452],
      [160.158, 187.205, 43.452],
      [213.924, 187.205, 43.452],
      [106.391, 187.205, 43.452],
      [52.625, 136.048, 43.452],
      [52.625, 84.892, 43.452],
      [52.625, 187.205, 43.452],
      [52.625, 33.736, 43.452],
      [160.158, 238.361, 43.452],
      [106.391, 238.361, 43.452],
      [213.924, 238.361, 43.452],
      [52.625, 238.361, 43.452],
    ],
    [244.09, 6.26, 20.7, 14.4]
  ),
] as const;

// U1, OrcaSlicer 2.5.1 Auto Arrange with rotations and default spacing.
// Compare the first plate for capacity, the entire same-size batch for print runs.
// The public tag project (schedule-sample.3mf) split into 22 + 12; the figurine into 19 + 19 + 14.
const gain = (packed: number, baseline: number) => Math.round(100 * (packed - baseline) / baseline);
const runsSaved = (runs: number) => Math.round(100 * (runs - 1) / runs);
const figurines = plates[0].copies.length;
export const impact = {
  tag: gain(34, 22),
  figurine: gain(figurines, plates[1].copies.length),
  manual: gain(figurines, 44),
  tagRuns: runsSaved(2),
  figurineRuns: runsSaved(3),
};
