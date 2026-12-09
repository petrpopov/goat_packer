/**
 * Канал системных вызовов WASI между потоками пакера и воркером-ядром (kernel.worker.ts).
 *
 * Потоки WASM блокируются в Atomics.wait, пока ядро выполняет вызов: файловая система и таблица
 * дескрипторов одна на все потоки, как у настоящего процесса (классы поворотов пишут кэш из потоков
 * rayon, поэтому у каждого потока своя ФС не годится). Ядро работает с общей памятью WASM напрямую.
 * Раскладка буфера: Int32 [замок, состояние, номер вызова, результат], затем 10 аргументов BigInt64.
 */
export const CHANNEL_BYTES = 96;

export const CTL = { LOCK: 0, STATE: 1, FN: 2, RET: 3 } as const;

/** Состояние канала: свободен, запрос ждёт ядро, ответ ждёт поток. */
export const STATE = { IDLE: 0, REQUEST: 1, RESPONSE: 2 } as const;

/** Вызовы WASI preview1, которые выполняет ядро (остальные поток выполняет сам). */
export const FN = {
  fd_prestat_get: 1,
  fd_prestat_dir_name: 2,
  fd_fdstat_get: 3,
  fd_filestat_get: 4,
  path_filestat_get: 5,
  path_open: 6,
  fd_close: 7,
  fd_read: 8,
  fd_write: 9,
  fd_seek: 10,
  fd_readdir: 11,
  path_create_directory: 12,
  path_remove_directory: 13,
  path_unlink_file: 14,
  path_rename: 15,
  /** Не WASI: программа завершилась, ядро отдаёт файлы и выходит из цикла. */
  STOP: 99,
} as const;

export type KernelCall = (fn: number, ...args: (number | bigint)[]) => number;

/** Синхронный вызов ядра из потока WASM (блокирует поток до ответа). */
export function kernelCaller(channel: SharedArrayBuffer): KernelCall {
  const ctl = new Int32Array(channel, 0, 4);
  const args = new BigInt64Array(channel, 16, 10);
  return (fn, ...values) => {
    while (Atomics.compareExchange(ctl, CTL.LOCK, 0, 1) !== 0) Atomics.wait(ctl, CTL.LOCK, 1);
    ctl[CTL.FN] = fn;
    values.forEach((value, i) => {
      args[i] = typeof value === 'bigint' ? value : BigInt(value);
    });
    Atomics.store(ctl, CTL.STATE, STATE.REQUEST);
    Atomics.notify(ctl, CTL.STATE);
    while (Atomics.load(ctl, CTL.STATE) !== STATE.RESPONSE) Atomics.wait(ctl, CTL.STATE, STATE.REQUEST);
    const result = ctl[CTL.RET];
    Atomics.store(ctl, CTL.STATE, STATE.IDLE);
    Atomics.store(ctl, CTL.LOCK, 0);
    Atomics.notify(ctl, CTL.LOCK, 1);
    return result;
  };
}

/** Пул заранее запущенных потоков: [счётчик tid, затем на слот: состояние, tid, аргумент, запас]. */
export const POOL_SLOT = { FREE: 0, CLAIMED: 1, GO: 2 } as const;
export const POOL_HEADER = 4;
export const POOL_SLOT_INTS = 4;

export function poolBuffer(slots: number): SharedArrayBuffer {
  const buffer = new SharedArrayBuffer((POOL_HEADER + slots * POOL_SLOT_INTS) * Int32Array.BYTES_PER_ELEMENT);
  // tid 0 — главный поток программы.
  new Int32Array(buffer)[0] = 1;
  return buffer;
}

/** Сообщения ядра и потоков странице. */
export type RuntimeMessage =
  | { kind: 'kernel-ready' }
  | { kind: 'output'; fd: 1 | 2; text: string }
  | { kind: 'files'; files: Record<string, Uint8Array> }
  | { kind: 'pool-ready'; slot: number }
  | { kind: 'trap'; tid: number; error: string }
  | { kind: 'done'; code: number; seconds: number; memoryBytes: number };
