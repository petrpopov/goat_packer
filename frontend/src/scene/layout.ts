import type { PackLayout } from '../api/types';
import type { Rect } from './bed';

/** Копия на столе: центр габарита модели, мм, и угол против часовой. */
export interface Placement {
  x: number;
  y: number;
  angleDeg: number;
}

export interface SceneLayout {
  placements: Placement[];
  footprintLoops: [number, number][][] | null;
  tower: Rect | null;
  /** Рабочая область пакера (с отступом от края, заданным пользователем); null — раскладки нет. */
  bed: Rect | null;
}

/** layout-событие пакера → пропсы сцены. Порядок копий — порядок пакера (от центра). */
export function sceneLayout(layout: PackLayout | null | undefined, legacyAngle = 0): SceneLayout {
  if (!layout) return { placements: [], footprintLoops: null, tower: null, bed: null };
  const [x0, y0, x1, y1] = layout.tower ?? [];
  const [bx0, by0, bx1, by1] = layout.bed;
  // Old web jobs used classes 0/180 plus the chosen plate turn. Copy order need not
  // start with the first class, so use the reported turn, not placements[0].
  const a = ((layout.footprint_frame === 'object' ? 0 : -legacyAngle) * Math.PI) / 180;
  const c = Math.cos(a),
    s = Math.sin(a);
  const loops = a
    ? layout.footprint.map((ring) => ring.map(([x, y]): [number, number] => [c * x - s * y, s * x + c * y]))
    : layout.footprint;
  return {
    placements: layout.placements.map(([x, y, angleDeg]) => ({ x, y, angleDeg })),
    footprintLoops: loops.length ? loops : null,
    tower: layout.tower ? { x0, y0, x1, y1 } : null,
    bed: layout.bed.length === 4 ? { x0: bx0, y0: by0, x1: bx1, y1: by1 } : null,
  };
}

/** Мировая позиция и поворот подложки с учётом смещения центра её текстуры в координатах детали. */
export function footprintPlacement(
  center: readonly [number, number],
  placement: Placement
): { x: number; y: number; angleRad: number } {
  const angleRad = (placement.angleDeg * Math.PI) / 180;
  const c = Math.cos(angleRad);
  const s = Math.sin(angleRad);
  return {
    x: placement.x + c * center[0] - s * center[1],
    y: placement.y + s * center[0] + c * center[1],
    angleRad,
  };
}
