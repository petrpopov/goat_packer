import { locale, tr } from '@/i18n';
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

export const decimal = (value: number) => String(Number(value.toFixed(3))).replace('.', locale() === 'ru' ? ',' : '.');

export function stepLabel(stage: string, detail: StageDetail): string | null {
  if (stage === 'orientation') {
    if (detail.phase === 'parallel') return tr('проверено углов: {0} из {1}',detail.step??0,detail.steps);
    if (detail.phase === 'estimate') return tr('оценка по геометрии');
    if (detail.turn_deg !== undefined) {
      const angle = `${decimal(detail.turn_deg)}°`;
      return detail.phase === 'finalist'
        ? tr('подготовка угла {0}', angle)
        : tr('угол {0} · вариант {1} из {2}', angle, (detail.step ?? 0) + 1, detail.steps);
    }
  }
  if (stage === 'geometry' || stage === 'modelling')
    return detail.rotation_deg !== undefined ? tr('поворот {0}°', decimal(detail.rotation_deg)) : null;
  if (stage !== 'packing') return null;
  if (detail.phase === 'parallel') return tr('проверено сеток: {0} из {1}', detail.step ?? 0, detail.steps);
  const parts: string[] = detail.turn_deg === undefined ? [] : [tr('угол {0}°', decimal(detail.turn_deg))];
  if ((detail.variants ?? 0) > 1) parts.push(tr('вариант зазора {0} из {1}', detail.variant ?? 1, detail.variants));
  if (detail.resolution_mm !== undefined) {
    const grid = tr('сетка {0} мм', decimal(detail.resolution_mm));
    parts.push(detail.phase === 'refine' ? tr('уточнение · {0}', grid) : grid);
  }
  return parts.length > 0 ? parts.join(' · ') : null;
}
