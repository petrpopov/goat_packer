import { tr } from '@/i18n';
/**
 * Запуск WASI-программы (пакер, wasm32-wasip1-threads) в браузере: ядро с файловой системой,
 * пул потоков и главный поток — каждый в своём воркере. Требует crossOriginIsolated
 * (SharedArrayBuffer). Запуск можно отменить: воркеры останавливаются, память освобождается.
 */
import { CHANNEL_BYTES, type RuntimeMessage, poolBuffer } from './channel';
import type { KernelInit } from './kernel.worker';
import type { ThreadInit } from './program';
import type { SingleInit } from './single.worker';

export interface WasiRun {
  module: WebAssembly.Module;
  args: string[];
  env: Record<string, string>;
  /** Потоков, которые программа может запросить (RAYON_NUM_THREADS + запас на std::thread). */
  threads: number;
  files: Record<string, Uint8Array>;
  dirs: string[];
  /** Префиксы путей, файлы под которыми вернутся после завершения. */
  collect: string[];
  onOutput: (fd: 1 | 2, text: string) => void;
  signal?: AbortSignal;
}

export interface WasiResult {
  code: number;
  seconds: number;
  memoryBytes: number;
  files: Record<string, Uint8Array>;
  traps: string[];
}

/** Начальная память 64 МиБ; растёт сама. Максимум — тот, с которым пакер слинкован (4 ГиБ). */
const INITIAL_PAGES = 1024;
const MAXIMUM_PAGES = 65_536;
/** Потоки сверх RAYON_NUM_THREADS: главный rayon-пул плюс редкие std::thread. */
const SPARE_THREADS = 4;

export class WasiAborted extends Error {
  constructor() {
    super(tr('Расчёт остановлен'));
  }
}

async function runSingle({ signal, onOutput, ...data }: WasiRun): Promise<WasiResult> {
  const worker = new Worker(new URL('./single.worker.ts', import.meta.url), { type: 'module' });
  let cancel: () => void = () => undefined;
  try {
    return await new Promise<WasiResult>((resolve, reject) => {
      cancel = () => reject(new WasiAborted());
      if (signal?.aborted) return cancel();
      signal?.addEventListener('abort', cancel, { once: true });
      let result: Extract<RuntimeMessage, { kind: 'done' }> | undefined;
      worker.onerror = (error) => reject(new Error(error.message));
      worker.onmessage = ({ data: msg }: MessageEvent<RuntimeMessage>) => {
        if (msg.kind === 'output') onOutput(msg.fd, msg.text);
        if (msg.kind === 'trap') reject(new Error(msg.error));
        if (msg.kind === 'done') result = msg;
        if (msg.kind === 'files' && result) resolve({ ...result, files: msg.files, traps: [] });
      };
      worker.postMessage(data satisfies SingleInit);
    });
  } finally {
    signal?.removeEventListener('abort', cancel);
    worker.terminate();
  }
}

export async function runWasi(run: WasiRun, single = false): Promise<WasiResult> {
  if (single) return runSingle(run);
  const memory = new WebAssembly.Memory({ initial: INITIAL_PAGES, maximum: MAXIMUM_PAGES, shared: true });
  const channel = new SharedArrayBuffer(CHANNEL_BYTES);
  const poolSize = run.threads + SPARE_THREADS;
  const pool = poolBuffer(poolSize);
  const workers: Worker[] = [];
  const traps: string[] = [];
  const stop = () => workers.forEach((worker) => worker.terminate());

  try {
    const kernel = new Worker(new URL('./kernel.worker.ts', import.meta.url), { type: 'module' });
    workers.push(kernel);
    const filesReady = new Promise<Record<string, Uint8Array>>((resolve) => {
      kernel.onmessage = ({ data }: MessageEvent<RuntimeMessage>) => {
        if (data.kind === 'output') run.onOutput(data.fd, data.text);
        if (data.kind === 'files') resolve(data.files);
      };
    });
    const init: KernelInit = { memory, channel, dirs: run.dirs, files: run.files, collect: run.collect };
    kernel.postMessage(init);

    const shared = { module: run.module, memory, channel, pool, poolSize, args: run.args, env: run.env };
    // Ловушка рабочего потока оставляет главный ждать вечно: запуск сразу считается упавшим.
    let trapped: (error: Error) => void = () => undefined;
    const trap = new Promise<never>((_, reject) => {
      trapped = reject;
    });
    // Отказ после успешного завершения никто не ждёт: без пустого обработчика он стал бы «необработанным».
    trap.catch(() => undefined);
    const onThreadMessage = ({ data }: MessageEvent<RuntimeMessage>) => {
      if (data.kind !== 'trap') return;
      traps.push(`thread ${data.tid}: ${data.error}`);
      trapped(new Error(tr('Расчёт в браузере упал: {0}', data.error.split('\n')[0])));
    };
    const workerError = (event: ErrorEvent) => trapped(new Error(event.message || tr('Расчёт в браузере не удался')));
    kernel.onerror = workerError;
    const poolReady = Promise.all(
      Array.from({ length: poolSize }, (_, slot) => {
        const worker = new Worker(new URL('./thread.worker.ts', import.meta.url), { type: 'module' });
        worker.onerror = workerError;
        workers.push(worker);
        return new Promise<void>((ready) => {
          worker.onmessage = (event: MessageEvent<RuntimeMessage>) => {
            if (event.data.kind === 'pool-ready') ready();
            onThreadMessage(event);
          };
          worker.postMessage({ ...shared, role: 'pool', slot } satisfies ThreadInit);
        });
      })
    );

    await Promise.race([poolReady, trap]);
    const main = new Worker(new URL('./thread.worker.ts', import.meta.url), { type: 'module' });
    main.onerror = workerError;
    workers.push(main);
    const aborted = new Promise<never>((_, reject) => {
      if (run.signal?.aborted) reject(new WasiAborted());
      run.signal?.addEventListener('abort', () => reject(new WasiAborted()), { once: true });
    });
    aborted.catch(() => undefined);
    const done = new Promise<Extract<RuntimeMessage, { kind: 'done' }>>((resolve) => {
      main.onmessage = (event: MessageEvent<RuntimeMessage>) => {
        if (event.data.kind === 'done') resolve(event.data);
        onThreadMessage(event);
      };
      main.postMessage({ ...shared, role: 'main', slot: -1 } satisfies ThreadInit);
    });
    const finished = await Promise.race([done, aborted, trap]);
    const files = await Promise.race([filesReady, aborted, trap]);
    return { code: finished.code, seconds: finished.seconds, memoryBytes: finished.memoryBytes, files, traps };
  } finally {
    stop();
  }
}
