export interface StageDetail {
  step?: number;
  steps?: number;
  rotation_deg?: number;
  variants?: number;
  variant?: number;
  resolution_mm?: number;
  phase?: string;
  turn_deg?: number;
}

export const decimal = (value: number) => String(Number(value.toFixed(3))).replace('.', ',');

export function stepLabel(stage: string, detail: StageDetail): string | null {
  if (stage === 'orientation') {
    if (detail.phase === 'estimate') return 'оценка по геометрии';
    if (detail.turn_deg !== undefined) {
      const angle = `${decimal(detail.turn_deg)}°`;
      return detail.phase === 'finalist'
        ? `подготовка угла ${angle}`
        : `угол ${angle} · вариант ${(detail.step ?? 0) + 1} из ${detail.steps}`;
    }
  }
  if (stage === 'geometry' || stage === 'modelling')
    return detail.rotation_deg !== undefined ? `поворот ${decimal(detail.rotation_deg)}°` : null;
  if (stage !== 'packing') return null;
  const parts: string[] = detail.turn_deg === undefined ? [] : [`угол ${decimal(detail.turn_deg)}°`];
  if ((detail.variants ?? 0) > 1) parts.push(`вариант зазора ${detail.variant ?? 1} из ${detail.variants}`);
  if (detail.resolution_mm !== undefined) {
    const grid = `сетка ${decimal(detail.resolution_mm)} мм`;
    parts.push(detail.phase === 'refine' ? `уточнение · ${grid}` : grid);
  }
  return parts.length > 0 ? parts.join(' · ') : null;
}
