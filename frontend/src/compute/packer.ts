import { standalone } from '@/api/http';
/**
 * Пакер в браузере: тот же colored_3mf_packer, собранный под wasm32-wasip1-threads
 * (deploy/build-wasm.sh). Модуль компилируется один раз на вкладку.
 */
import { type WasiResult, type WasiRun, runWasi } from './wasi/runWasi';

/** Free can still run when a browser does not expose shared memory. */
export const singleThread =
  standalone &&
  (!globalThis.crossOriginIsolated ||
    typeof SharedArrayBuffer === 'undefined' ||
    (globalThis.navigator?.hardwareConcurrency ?? 1) < 4);
const PACKER_URL = singleThread ? '/free/single.wasm' : '/wasm/packer.wasm';
/** Больше потоков почти не ускоряет (часть расчёта последовательна), а память растёт. */
export const MAX_LOCAL_THREADS = 16;

let compiled: Promise<WebAssembly.Module> | null = null;

export function packerModule(): Promise<WebAssembly.Module> {
  compiled ??= WebAssembly.compileStreaming(fetch(PACKER_URL)).catch((error: unknown) => {
    compiled = null;
    throw error;
  });
  return compiled;
}

/** Сколько потоков дать расчёту на этом компьютере. */
export function localThreads(): number {
  if (singleThread) return 1;
  return Math.max(1, Math.min(navigator.hardwareConcurrency || 1, MAX_LOCAL_THREADS));
}

export type PackerRun = Omit<WasiRun, 'module' | 'env' | 'threads'> & { threads?: number };

export async function runPacker(run: PackerRun): Promise<WasiResult> {
  const threads = run.threads ?? localThreads();
  return runWasi(
    {
      ...run,
      module: await packerModule(),
      threads,
      // Стек потока rayon — 8 МиБ, как главного (deploy/build-wasm.sh): штатного WASI не хватало.
      // GOAT_LOG_FORMAT=json — те же события этапов, что у задачи на сервере.
      env: { RAYON_NUM_THREADS: String(threads), RUST_MIN_STACK: '8388608', GOAT_LOG_FORMAT: 'json' },
    },
    singleThread
  );
}
