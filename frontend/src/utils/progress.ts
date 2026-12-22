import { serverText, tr } from '@/i18n';
/** Этапы упаковки для шкалы и строки статуса (протокол stage-событий colored_3mf_packer). */

import type { JobStage, PackStageId, StageSpan } from '../api/types';
import { stepLabel } from './stageDetail';
import { formatDuration } from './format';

/** Канонический порядок этапов; необязательные — те, в которые пакер заходит не всегда. */
const ORDER: { id: PackStageId; label: string; optional: boolean }[] = [
  // У прежних задач без плана остаются исторические этапы нарезки.
  { id: 'probe_slice', get label() { return tr('Пробная нарезка 1 объекта'); }, optional: false },
  { id: 'modelling', get label() { return tr('Модель поддержек'); }, optional: true },
  { id: 'geometry', get label() { return tr('Геометрия модели'); }, optional: true },
  { id: 'orientation', get label() { return tr('Подбор угла'); }, optional: true },
  { id: 'packing', get label() { return tr('Раскладка'); }, optional: false },
  { id: 'sample_slice', get label() { return tr('Пробная нарезка нескольких объектов'); }, optional: true },
  { id: 'estimating', get label() { return tr('Оценка времени печати'); }, optional: true },
  { id: 'scheduling', get label() { return tr('Расписание и файлы'); }, optional: true },
  { id: 'assembling', get label() { return tr('Сборка проекта'); }, optional: false },
  { id: 'final_slice', get label() { return tr('Нарезка стола'); }, optional: false },
  { id: 'gcode_check', get label() { return tr('Проверка поддержек по слоям'); }, optional: true },
  { id: 'repacking', get label() { return tr('Перепаковка'); }, optional: true },
  { id: 'window_slice', get label() { return tr('Подбор под окно времени'); }, optional: true },
  { id: 'writing', get label() { return tr('Запись результата'); }, optional: false },
];

/** Older auto-orient workers interleaved model/pack spans until assembly. Present that
 * initial block as one timed operation, without hiding any subsequent verification/repack. */
export function packProgress(stage: JobStage, autoOrient: boolean): JobStage {
  if (stage.stepDetail) return { ...stage, label: stepLabel(stage.id, stage.stepDetail) ?? stage.label };
  if (!autoOrient || stage.planned?.includes('orientation')) return stage;
  const search = (id: string) => id === 'modelling' || id === 'packing';
  const history = stage.history ?? [];
  if (!history.length || !search(history[0].id)) return stage;
  const next = history.findIndex((span) => !search(span.id));
  const end = next < 0 ? history.length : next;
  const first = history[0],
    last = history[end - 1];
  const grouped = [
    { ...first, id: 'orientation', endedAtMs: last.endedAtMs, note: tr('включая итоговую раскладку') },
    ...history.slice(end),
  ];
  const current = next < 0;
  const angle = /(?:rotation|turn|поворот)\s+(-?[\d.,]+)°/i.exec(stage.label ?? stage.detail ?? '')?.[1];
  return {
    ...stage,
    history: grouped,
    visited: [...new Set(grouped.map((span) => span.id))],
    planned: stage.planned && [...new Set(stage.planned.map((id) => (search(id) ? 'orientation' : id)))],
    ...(current
      ? {
          id: 'orientation',
          startedAtMs: first.startedAtMs,
          attempt: 1,
          elapsedSeconds: stage.elapsedSeconds + (stage.startedAtMs - first.startedAtMs) / 1000,
          expectedSeconds: null,
          label: angle ? tr('поворот {0}°', angle) : tr('сравнение раскладок'),
        }
      : {}),
  };
}

/** Оставшееся время этапа: «осталось ≈ 3 мин»; null — у пакера нет оценки. */
export function remainingText(elapsedSeconds: number, expectedSeconds: number | null): string | null {
  if (expectedSeconds == null || !Number.isFinite(expectedSeconds) || expectedSeconds <= 0) return null;
  const left = expectedSeconds - elapsedSeconds;
  // Оценка пакера грубая: перебор до полутора оценок — ещё норма, «< 1 мин», а не тревога.
  if (left <= 0) return elapsedSeconds < expectedSeconds * 1.5 ? tr('осталось < 1 мин') : tr('дольше обычного');
  if (left < 60) return tr('осталось < 1 мин');
  return tr('осталось ≈ {0} мин', Math.ceil(left / 60));
}

/** Сколько этап идёт сейчас: серверное значение + время, прошедшее с получения ответа. */
export function stageElapsed(stage: JobStage, receivedAtMs: number | undefined, nowMs: number): number {
  const sinceReceived = receivedAtMs == null ? 0 : Math.max(0, nowMs - receivedAtMs) / 1000;
  return stage.elapsedSeconds + sinceReceived;
}

/**
 * Время идущего этапа: «осталось ≈ 3 мин», а без оценки пакера — сколько он уже длится («2 мин 05 с»).
 * Без слова «идёт»: тикающее время и так говорит, что этап не закончился.
 */
export function stageClockText(elapsedSeconds: number, expectedSeconds: number | null): string {
  return remainingText(elapsedSeconds, expectedSeconds) ?? formatDuration(elapsedSeconds);
}

/**
 * Похоже на JSON-объект — такое пользователю не показываем (страховка поверх бэкенда). Только
 * «{»: строки планировщика начинаются с «[Принтер]» и должны показываться.
 */
export function looksLikeJson(text: string | null | undefined): boolean {
  return (text?.trim() ?? '').startsWith('{');
}

/** Полосы процента этапов — те же, что у бэкенда (ProgressTracker.PackStage): по ним срез в сцене. */
const BANDS: Partial<Record<PackStageId, [number, number]>> = {
  probe_slice: [1, 15],
  final_slice: [33, 78],
};

/** Подписи повторного захода: после перепаковки пакер снова собирает, режет и проверяет. */
const REPEAT_LABEL: Partial<Record<PackStageId, string>> = {
  get assembling() { return tr('Повторная сборка'); },
  get final_slice() { return tr('Повторная нарезка'); },
  get gcode_check() { return tr('Повторная проверка поддержек'); },
};

/** Высота плоскости среза в сцене как доля высоты модели (1 — модель целиком). */
export function sceneClip(stageId: string, percent: number): number {
  if (stageId !== 'probe_slice' && stageId !== 'final_slice') return 1;
  const [start, end] = BANDS[stageId]!;
  return Math.min(1, Math.max(0, (percent - start) / (end - start)));
}

/** Строка статуса: подпись текущего этапа и «этап N из M» (M растёт, если понадобились необязательные). */
export interface StripStage {
  label: string;
  step: number;
  steps: number;
  /** Живая подпись шага внутри этапа («поворот 180° · прогон 3 (до 8)»), если пакер её шлёт. */
  sublabel?: string;
}

/**
 * Этапы, которые пакер шлёт шагами (прогоны пробы, варианты зазора и уровни сетки): подряд идущие
 * заходы — один этап. Старые задачи хранят каждый шаг отдельным заходом, поэтому они склеиваются и тут.
 */
const STEPPED: ReadonlySet<string> = new Set(['probe_slice', 'modelling', 'packing']);

/** Пункт списка этапов в панели «этапы»: пройденные, текущий и ещё обязательные. */
export interface StageItem {
  key: string;
  label: string;
  state: 'done' | 'current' | 'pending';
}

function stagePlan(stage: JobStage) {
  const visited = stage.visited.length ? stage.visited : [stage.id];
  const currentIndex = ORDER.findIndex((step) => step.id === stage.id);
  const furthest = ORDER.reduce(
    (max, step, index) => (step.id !== stage.id && visited.includes(step.id) ? Math.max(max, index) : max),
    -1
  );
  // Повторный заход: после перепаковки пакер снова собирает, режет и проверяет.
  const repeat = (currentIndex >= 0 && furthest > currentIndex) || stage.attempt > 1;
  const from = Math.max(currentIndex, furthest);
  // Строим этапы текущей задачи по её плану; без плана (старый пакер) — обязательные
  // этапы канонического порядка.
  const planned = stage.planned?.length ? new Set(stage.planned) : null;
  const remaining = ORDER.filter(
    (step, index) => index > from && !visited.includes(step.id) && (planned ? planned.has(step.id) : !step.optional)
  );
  const label =
    (repeat ? REPEAT_LABEL[stage.id as PackStageId] : undefined) ??
    ORDER.find((step) => step.id === stage.id)?.label ??
    tr('Упаковка');
  return { visited, repeat, remaining, label };
}

export function stripStage(stage: JobStage): StripStage {
  const { visited, repeat, remaining, label } = stagePlan(stage);
  const step = visited.length + (repeat ? Math.max(1, stage.attempt - 1) : 0);
  return { label, step, steps: step + remaining.length, sublabel: stage.label ? serverText(stage.label) : undefined };
}

export function stageItems(stage: JobStage): StageItem[] {
  const { visited, repeat, remaining, label } = stagePlan(stage);
  const labelOf = (id: string) => ORDER.find((step) => step.id === id)?.label ?? id;
  const items: StageItem[] = visited
    .filter((id) => repeat || id !== stage.id)
    .map((id) => ({ key: id, label: labelOf(id), state: 'done' }));
  items.push({ key: `${stage.id}:current`, label, state: 'current' });
  for (const step of remaining) items.push({ key: step.id, label: step.label, state: 'pending' });
  return items;
}

/** Строка панели «Инфо»: этап, его состояние и длительность, с (null — неизвестна). */
export interface StageRow {
  key: string;
  label: string;
  state: 'done' | 'current' | 'pending' | 'failed';
  seconds: number | null;
  /** Подпись шагов: у идущего этапа — текущий шаг, у пройденного — итог («0°: 5 прогонов · 180°: из кэша»). */
  note?: string;
}

/** Склеивает подряд идущие заходы пошаговых этапов ([STEPPED]) в один: начало первого, конец последнего. */
function mergeSteps(history: StageSpan[]): StageSpan[] {
  const merged: StageSpan[] = [];
  for (const span of history) {
    const last = merged.at(-1);
    if (last && last.id === span.id && STEPPED.has(span.id)) {
      merged[merged.length - 1] = { ...last, endedAtMs: span.endedAtMs, note: span.note ?? last.note };
    } else merged.push(span);
  }
  return merged;
}

/**
 * Этапы с длительностями из истории заходов (бэкенд хранит её и после завершения задачи). running —
 * последний открытый заход идёт сейчас (его время — elapsedNow); у завершённой задачи открытый заход
 * закрывается её finishedAtMs, failed — на нём задача упала. Без истории (старые задачи) — прежний
 * список без времени.
 */
export function stageRows(
  stage: JobStage,
  {
    running,
    failed,
    elapsedNow,
    finishedAtMs,
  }: { running: boolean; failed: boolean; elapsedNow: number; finishedAtMs: number | null }
): StageRow[] {
  const history = mergeSteps(stage.history ?? []);
  if (!history.length) return stageItems(stage).map((item) => ({ ...item, seconds: null }));
  const labelOf = (id: string) => ORDER.find((step) => step.id === id)?.label ?? id;
  const seen = new Set<string>();
  const rows: StageRow[] = history.map((span, index) => {
    const repeat = span.attempt > 1 || seen.has(span.id);
    seen.add(span.id);
    const last = index === history.length - 1;
    const open = span.endedAtMs == null;
    const seconds = !open
      ? (span.endedAtMs! - span.startedAtMs) / 1000
      : running && last
        ? elapsedNow
        : finishedAtMs != null
          ? (finishedAtMs - span.startedAtMs) / 1000
          : null;
    const current = running && last;
    const note = (current ? stage.label : null) ?? span.note ?? undefined;
    return {
      key: `${span.id}:${index}`,
      label: (repeat ? REPEAT_LABEL[span.id as PackStageId] : undefined) ?? labelOf(span.id),
      state: current ? 'current' : failed && last ? 'failed' : 'done',
      seconds: seconds == null ? null : Math.max(0, seconds),
      ...(note ? { note: serverText(note) } : {}),
    };
  });
  if (running)
    for (const step of stagePlan(stage).remaining)
      rows.push({ key: step.id, label: step.label, state: 'pending', seconds: null });
  return rows;
}
