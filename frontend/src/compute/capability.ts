import { tr } from '@/i18n';
/**
 * Может ли этот браузер считать упаковку сам. Проверки дешёвые и без расчёта; скорость
 * проверяет отдельно калибровочный тест (benchmark.ts).
 */
import { localThreads, singleThread } from './packer';

/** Меньше потоков — расчёт заметно дольше сервера, предлагать не стоит. */
const MIN_THREADS = 4;
/** Пик памяти задачи в браузере: 1.15–1.27 ГиБ (P1S/A2L, спайк 2026-11-18) + запас. */
const JOB_MEMORY_BYTES = 1.4 * 1024 ** 3;
const PAGE_BYTES = 65_536;
/** navigator.deviceMemory (только Chromium, ГиБ, округлено и не больше 8). */
const MIN_DEVICE_MEMORY_GB = 4;

export type Capability = { ok: true; threads: number } | { ok: false; reason: string };

/**
 * Резервирует общую память размером с задачу и сразу отпускает: телефоны и слабые машины
 * отказывают здесь, а не посреди расчёта. Страницы не трогаются, поэтому реальной памяти это не стоит.
 */
function canReserveJobMemory(): boolean {
  try {
    const pages = Math.ceil(JOB_MEMORY_BYTES / PAGE_BYTES);
    new WebAssembly.Memory({ initial: pages, maximum: pages, shared: !singleThread });
    return true;
  } catch {
    return false;
  }
}

export function localCapability(): Capability {
  if (typeof WebAssembly === 'undefined')
    return { ok: false, reason: tr('WebAssembly недоступен. Откройте страницу в браузере с поддержкой WebAssembly.') };
  if (!singleThread && (typeof SharedArrayBuffer === 'undefined' || !globalThis.crossOriginIsolated)) {
    return { ok: false, reason: tr('браузер не даёт нужных функций (SharedArrayBuffer)') };
  }
  const threads = localThreads();
  if (!singleThread && threads < MIN_THREADS)
    return { ok: false, reason: tr('у компьютера {0} потока — расчёт был бы долгим', threads) };
  const deviceMemory = (navigator as Navigator & { deviceMemory?: number }).deviceMemory;
  if ((deviceMemory !== undefined && deviceMemory < MIN_DEVICE_MEMORY_GB) || !canReserveJobMemory()) {
    return { ok: false, reason: tr('браузеру не хватает памяти для расчёта (нужно ~1.3 ГБ)') };
  }
  return { ok: true, threads };
}
