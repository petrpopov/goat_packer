/**
 * Где задача кончится раньше: оценки «этот компьютер» и «сервер» из одного калибровочного теста
 * (spec 2026-11-18-browser-compute-design, «Calibration workload»). Только чистые функции.
 */
import type { PackPrecision } from '../api/types';

/** Серверная сторона оценки (GET /api/v2/compute): живые значения исполнителя и очереди. */
export interface ServerCompute {
  threadsPerJob: number;
  benchmarkSeconds: number | null;
  medianJobSeconds: number | null;
  /** Задач профиля в выборке медианы. */
  samples: number;
  queue: { waiting: number; running: number; slots: number };
  estimatedWaitSeconds: number | null;
  paused: boolean;
}

/**
 * Тест недооценивает штраф WASM: задачи в Chrome идут в 1.41–1.74 раза дольше нативных, тест —
 * в 1.10–1.19 (отношение 1.25–1.46, в среднем 1.34 по U1/P1S/A2L на 2 и 8 потоках).
 */
export const WASM_JOB_FACTOR = 1.35;
/** Разброс оценки компьютера: ±15 % по тому же замеру. */
export const LOCAL_SPREAD = 0.15;
/** Задача / тест на сервере, пока у профиля нет 5 задач в истории (U1/P1S/A2L точно: 20–39). */
export const JOB_PER_BENCHMARK: Record<PackPrecision, number> = { precise: 30, fast: 15 };
/** Разница меньше этой доли — «примерно одинаково», по умолчанию сервер (решение владельца). */
export const CLOSE_SHARE = 0.2;

export interface Range {
  from: number;
  to: number;
}

export interface PlaceEstimate {
  local: Range | null;
  serverCompute: number | null;
  serverWait: number | null;
  recommended: 'local' | 'server';
  /** Обе оценки есть (или сервер на паузе): только тогда можно честно сказать, где быстрее. */
  compared: boolean;
  /** Оценки отличаются меньше чем на CLOSE_SHARE: метки «быстрее» нет. */
  close: boolean;
}

/** Время задачи на сервере: медиана истории профиля, иначе из теста сервера. */
export function serverJobSeconds(server: ServerCompute, precision: PackPrecision): number | null {
  if (server.medianJobSeconds !== null) return server.medianJobSeconds;
  return server.benchmarkSeconds !== null ? server.benchmarkSeconds * JOB_PER_BENCHMARK[precision] : null;
}

export function placeEstimate(
  server: ServerCompute | null,
  localBenchmarkSeconds: number | null,
  precision: PackPrecision
): PlaceEstimate {
  const serverCompute = server ? serverJobSeconds(server, precision) : null;
  const serverWait = server ? (server.estimatedWaitSeconds ?? 0) : null;
  let localMid: number | null = null;
  if (localBenchmarkSeconds !== null) {
    localMid =
      serverCompute !== null && server?.benchmarkSeconds
        ? (serverCompute * localBenchmarkSeconds * WASM_JOB_FACTOR) / server.benchmarkSeconds
        : localBenchmarkSeconds * JOB_PER_BENCHMARK[precision] * WASM_JOB_FACTOR;
  }
  const local = localMid === null ? null : { from: localMid * (1 - LOCAL_SPREAD), to: localMid * (1 + LOCAL_SPREAD) };
  const serverTotal = serverCompute === null ? null : serverCompute + (serverWait ?? 0);
  if (localMid === null || serverTotal === null) {
    const paused = localMid !== null && server?.paused === true;
    return {
      local,
      serverCompute,
      serverWait,
      recommended: paused ? 'local' : 'server',
      compared: paused,
      close: false,
    };
  }
  const close = Math.abs(localMid - serverTotal) / Math.max(localMid, serverTotal) < CLOSE_SHARE;
  // Сервер на паузе задачи не берёт: компьютер, как бы ни сравнивались оценки.
  const recommended = server?.paused || (!close && localMid < serverTotal) ? 'local' : 'server';
  return { local, serverCompute, serverWait, recommended, compared: true, close };
}
