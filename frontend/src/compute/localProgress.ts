/**
 * Прогресс задачи, посчитанной в браузере, из JSON-событий пакера (GOAT_LOG_FORMAT=json): тот же
 * JobStage, процент и русское сообщение, что сервер строит в ProgressTracker.kt / PackStage.kt /
 * StageLabels.kt. Перенесена только структурированная часть: в браузере пакер всегда шлёт события,
 * а этапов со слайсером (проба, нарезки, перепаковка) здесь не бывает.
 */
import type { JobStage, PackLayout, StageSpan } from '../api/types';
import { objectsText, pluralRu } from '../utils/format';

interface StageBand {
  start: number;
  end: number;
  defaultSeconds: number;
}

/** Полосы шкалы — как у PackStage.kt (сервер и браузер двигают шкалу одинаково). */
const BANDS: Record<string, StageBand> = {
  modelling: { start: 1, end: 15, defaultSeconds: 30 },
  packing: { start: 15, end: 24, defaultSeconds: 60 },
  estimating: { start: 24, end: 30, defaultSeconds: 2 },
  assembling: { start: 30, end: 33, defaultSeconds: 10 },
  writing: { start: 95, end: 99, defaultSeconds: 10 },
};
const MAX_RUNNING_PERCENT = 99;
const MAX_FRACTION = 0.95;
const LINEAR_FRACTION = 0.8;
const TAIL_DECAY = 0.4;
/** Шаг этапа (уровень сетки раскладки), пока ни один не завершён, с. */
const STEP_SECONDS = 15;

interface StageDetail {
  step?: number;
  steps?: number;
  rotation_deg?: number;
  variants?: number;
  variant?: number;
  resolution_mm?: number;
  phase?: string;
}

interface PackerEvent {
  event?: string;
  stage?: string;
  stages?: string[];
  expected_s?: number;
  objects?: number;
  detail?: StageDetail;
}

/** Доля этапа по времени: линейно до 80 % ожидаемого, дальше асимптотически к 95 %. */
export function timeFraction(elapsedSeconds: number, expectedSeconds: number): number {
  const ratio = Math.max(0, elapsedSeconds / Math.max(1, expectedSeconds));
  if (ratio <= LINEAR_FRACTION) return ratio;
  return LINEAR_FRACTION + (MAX_FRACTION - LINEAR_FRACTION) * (1 - Math.exp(-(ratio - LINEAR_FRACTION) / TAIL_DECAY));
}

const decimal = (value: number) => String(Number(value.toFixed(3))).replace('.', ',');

function stepLabel(stage: string, detail: StageDetail): string | null {
  if (stage === 'modelling')
    return detail.rotation_deg !== undefined ? `поворот ${decimal(detail.rotation_deg)}°` : null;
  if (stage !== 'packing') return null;
  const parts: string[] = [];
  if ((detail.variants ?? 0) > 1) parts.push(`вариант зазора ${detail.variant ?? 1} из ${detail.variants}`);
  if (detail.resolution_mm !== undefined) {
    const grid = `сетка ${decimal(detail.resolution_mm)} мм`;
    parts.push(detail.phase === 'refine' ? `уточнение · ${grid}` : grid);
  }
  return parts.length > 0 ? parts.join(' · ') : null;
}

export class LocalProgress {
  private stage: string | null = null;
  private stageStartedAt = 0;
  private expected: number | null = null;
  private objects: number | null = null;
  private bandStart = 0;
  private bandEnd = 0;
  private exact = 0;
  private step: number | null = null;
  private steps: number | null = null;
  private stepStartedAt = 0;
  private readonly stepDurations: number[] = [];
  private label: string | null = null;
  private planned: string[] = [];
  private readonly history: StageSpan[] = [];
  private readonly visited: string[] = [];
  private rotations: string[] = [];
  private resolutions: string[] = [];
  private variants = 0;
  layout: PackLayout | null = null;
  percent = 0;

  constructor(private readonly clock: () => number = Date.now) {}

  /** Одна строка вывода пакера; не-JSON строки прогресс не двигают. */
  onLine(line: string) {
    const trimmed = line.trim();
    if (!trimmed.startsWith('{') || !trimmed.endsWith('}')) return;
    let event: PackerEvent;
    try {
      event = JSON.parse(trimmed) as PackerEvent;
    } catch {
      return;
    }
    if (event.event === 'layout') this.layout = event as unknown as PackLayout;
    else if (event.event === 'plan') this.planned = (event.stages ?? []).filter((id) => typeof id === 'string');
    else if (event.event === 'stage' && event.stage && BANDS[event.stage]) this.onStage(event.stage, event);
    this.recompute();
  }

  private onStage(next: string, event: PackerEvent) {
    const objects = typeof event.objects === 'number' && event.objects > 0 ? event.objects : null;
    // Следующее событие того же этапа — шаг внутри него, а не новый заход.
    if (next !== this.stage) this.enter(next, event.expected_s && event.expected_s > 0 ? event.expected_s : null);
    if (objects !== null) this.objects = objects;
    if (event.detail) this.applyDetail(next, event.detail);
  }

  private enter(next: string, expected: number | null) {
    const now = this.clock();
    const open = this.history.at(-1);
    if (open && open.endedAtMs === null) open.endedAtMs = now;
    this.stage = next;
    this.stageStartedAt = now;
    this.expected = expected;
    this.objects = null;
    if (!this.visited.includes(next)) this.visited.push(next);
    this.history.push({ id: next, attempt: 1, startedAtMs: now, endedAtMs: null, note: null });
    this.step = null;
    this.steps = null;
    this.stepStartedAt = now;
    this.stepDurations.length = 0;
    this.label = null;
    this.rotations = [];
    this.resolutions = [];
    this.variants = 0;
    const band = BANDS[next];
    this.bandStart = Math.max(band.start, this.exact);
    this.bandEnd =
      band.end - this.bandStart >= 2 ? band.end : this.bandStart + (MAX_RUNNING_PERCENT - this.bandStart) / 2;
  }

  private applyDetail(stage: string, detail: StageDetail) {
    const now = this.clock();
    if (typeof detail.step === 'number' && typeof detail.steps === 'number' && detail.steps > 0) {
      if (this.step !== null && detail.step === this.step + 1)
        this.stepDurations.push((now - this.stepStartedAt) / 1000);
      if (this.step === null || detail.step !== this.step) this.stepStartedAt = now;
      this.step = Math.min(Math.max(detail.step, 0), detail.steps);
      this.steps = detail.steps;
    }
    this.label = stepLabel(stage, detail);
    if (detail.rotation_deg !== undefined) {
      const rotation = `${decimal(detail.rotation_deg)}°`;
      if (!this.rotations.includes(rotation)) this.rotations.push(rotation);
    }
    this.variants = Math.max(this.variants, detail.variants ?? 0);
    if (detail.resolution_mm !== undefined) {
      const grid = decimal(detail.resolution_mm);
      if (!this.resolutions.includes(grid)) this.resolutions.push(grid);
    }
    const open = this.history.at(-1);
    if (open) open.note = this.note(stage);
  }

  private note(stage: string): string | null {
    if (stage === 'modelling') return this.rotations.length > 0 ? `повороты ${this.rotations.join(', ')}` : null;
    if (stage !== 'packing') return null;
    const parts: string[] = [];
    if (this.variants > 1)
      parts.push(`${this.variants} ${pluralRu(this.variants, ['вариант', 'варианта', 'вариантов'])} зазора`);
    if (this.resolutions.length > 0) parts.push(`сетка ${this.resolutions.join(' → ')} мм`);
    return parts.length > 0 ? parts.join(' · ') : null;
  }

  private recompute() {
    if (!this.stage) return;
    const now = this.clock();
    const elapsed = Math.max(0, now - this.stageStartedAt) / 1000;
    let fraction = timeFraction(elapsed, this.expected ?? BANDS[this.stage].defaultSeconds);
    if (this.step !== null && this.steps !== null) {
      const stepElapsed = Math.max(0, now - this.stepStartedAt) / 1000;
      const stepExpected =
        this.stepDurations.length > 0
          ? this.stepDurations.reduce((a, b) => a + b, 0) / this.stepDurations.length
          : STEP_SECONDS;
      fraction = Math.min((this.step + timeFraction(stepElapsed, stepExpected)) / this.steps, MAX_FRACTION);
    }
    const candidate = this.bandStart + (this.bandEnd - this.bandStart) * Math.min(Math.max(fraction, 0), MAX_FRACTION);
    this.exact = Math.min(Math.max(this.exact, candidate), MAX_RUNNING_PERCENT);
    this.percent = Math.min(Math.max(this.percent, Math.floor(this.exact)), MAX_RUNNING_PERCENT);
  }

  /** Пересчёт по часам, без новой строки (шкала идёт, пока пакер молчит). */
  tick() {
    this.recompute();
  }

  message(): string {
    const sub = this.label ? ` · ${this.label}` : '';
    switch (this.stage) {
      case 'modelling':
        return `Модель поддержек${sub}`;
      case 'packing':
        return `Раскладка объектов${sub}`;
      case 'estimating':
        return `Оценка времени печати${sub}`;
      case 'assembling':
        return `Сборка проекта${this.objects ? ` (${objectsText(this.objects)})` : ''}`;
      case 'writing':
        return 'Запись результата';
      default:
        return 'Запуск расчёта в браузере';
    }
  }

  jobStage(): JobStage | null {
    if (!this.stage) return null;
    return {
      id: this.stage,
      startedAtMs: this.stageStartedAt,
      elapsedSeconds: Math.max(0, this.clock() - this.stageStartedAt) / 1000,
      expectedSeconds: this.expected,
      objects: this.objects,
      attempt: 1,
      visited: [...this.visited],
      detail: null,
      history: this.history.map((span) => ({ ...span })),
      label: this.label,
      planned: [...this.planned],
    };
  }

  /** Конец задачи: последний заход закрывается. */
  finish() {
    const open = this.history.at(-1);
    if (open && open.endedAtMs === null) open.endedAtMs = this.clock();
  }
}
