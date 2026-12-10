/// <reference lib="webworker" />
/**
 * Один поток пакера: главный (`_start`) или поток пула, ждущий `wasi thread-spawn`. Воркер нельзя
 * запустить, пока его создатель заблокирован в Atomics.wait, поэтому пул поднимается заранее (так же
 * делает emscripten). Файловые вызовы уходят в ядро (kernel.worker.ts); аргументы, окружение, часы и
 * случайные числа поток отдаёт сам.
 */
import {
  FN,
  type KernelCall,
  POOL_HEADER,
  POOL_SLOT,
  POOL_SLOT_INTS,
  type RuntimeMessage,
  kernelCaller,
} from './channel';

export interface ThreadInit {
  role: 'main' | 'pool';
  slot: number;
  module: WebAssembly.Module;
  memory: WebAssembly.Memory;
  channel: SharedArrayBuffer;
  pool: SharedArrayBuffer;
  poolSize: number;
  args: string[];
  env: Record<string, string>;
}

const CLOCK_REALTIME = 0;
const NANOS_PER_MILLI = 1_000_000;
/** crypto.getRandomValues заполняет не больше 64 КБ за вызов. */
const RANDOM_CHUNK = 65_536;
/** WASI: нет свободного потока в пуле. */
const EAGAIN = -6;

class ProcessExit extends Error {
  constructor(readonly code: number) {
    super(`exit ${code}`);
  }
}

const post = (message: RuntimeMessage) => postMessage(message);

function imports(init: ThreadInit, call: KernelCall): WebAssembly.Imports {
  const memoryBytes = () => new Uint8Array(init.memory.buffer);
  const view = () => new DataView(init.memory.buffer);
  const encoder = new TextEncoder();
  const environment = Object.entries(init.env).map(([key, value]) => `${key}=${value}`);
  const sizes = (list: string[], countPtr: number, bytesPtr: number) => {
    view().setUint32(countPtr, list.length, true);
    view().setUint32(
      bytesPtr,
      list.reduce((sum, item) => sum + encoder.encode(item).length + 1, 0),
      true
    );
    return 0;
  };
  const strings = (list: string[], ptrs: number, buf: number) => {
    for (const item of list) {
      view().setUint32(ptrs, buf, true);
      ptrs += 4;
      const encoded = encoder.encode(item + '\0');
      memoryBytes().set(encoded, buf);
      buf += encoded.length;
    }
    return 0;
  };
  const wasi: Record<string, (...args: never[]) => number> = {
    args_sizes_get: (count: number, size: number) => sizes(init.args, count, size),
    args_get: (ptrs: number, buf: number) => strings(init.args, ptrs, buf),
    environ_sizes_get: (count: number, size: number) => sizes(environment, count, size),
    environ_get: (ptrs: number, buf: number) => strings(environment, ptrs, buf),
    clock_time_get: (id: number, _precision: bigint, out: number) => {
      const millis = id === CLOCK_REALTIME ? Date.now() : performance.timeOrigin + performance.now();
      view().setBigUint64(out, BigInt(Math.round(millis * NANOS_PER_MILLI)), true);
      return 0;
    },
    random_get: (buf: number, len: number) => {
      // getRandomValues не принимает представления общей памяти: через копию.
      const random = new Uint8Array(len);
      for (let i = 0; i < len; i += RANDOM_CHUNK)
        crypto.getRandomValues(random.subarray(i, Math.min(len, i + RANDOM_CHUNK)));
      memoryBytes().set(random, buf);
      return 0;
    },
    sched_yield: () => 0,
    proc_exit: (code: number) => {
      throw new ProcessExit(code);
    },
  };
  for (const [name, id] of Object.entries(FN)) {
    if (id !== FN.STOP) wasi[name] = (...args: (number | bigint)[]) => call(id, ...args);
  }
  const pool = new Int32Array(init.pool);
  return {
    env: { memory: init.memory },
    wasi_snapshot_preview1: wasi,
    wasi: {
      'thread-spawn': (startArg: number) => {
        const tid = Atomics.add(pool, 0, 1);
        for (let slot = 0; slot < init.poolSize; slot++) {
          const base = POOL_HEADER + slot * POOL_SLOT_INTS;
          if (Atomics.compareExchange(pool, base, POOL_SLOT.FREE, POOL_SLOT.CLAIMED) === POOL_SLOT.FREE) {
            pool[base + 1] = tid;
            pool[base + 2] = startArg;
            Atomics.store(pool, base, POOL_SLOT.GO);
            Atomics.notify(pool, base);
            return tid;
          }
        }
        return EAGAIN;
      },
    },
  };
}

function runMain(init: ThreadInit, call: KernelCall) {
  const started = performance.now();
  let code = 0;
  try {
    // A missing WASI import fails at instantiation, before _start: report the trap too,
    // rather than leaving the page waiting forever for a dead worker.
    const instance = new WebAssembly.Instance(init.module, imports(init, call));
    (instance.exports._start as () => void)();
  } catch (error) {
    if (error instanceof ProcessExit) code = error.code;
    else {
      code = -1;
      post({ kind: 'trap', tid: 0, error: String((error as Error)?.stack ?? error) });
    }
  }
  call(FN.STOP);
  post({
    kind: 'done',
    code,
    seconds: (performance.now() - started) / 1000,
    memoryBytes: init.memory.buffer.byteLength,
  });
}

function runPooled(init: ThreadInit, call: KernelCall) {
  const pool = new Int32Array(init.pool);
  const base = POOL_HEADER + init.slot * POOL_SLOT_INTS;
  post({ kind: 'pool-ready', slot: init.slot });
  for (let state = Atomics.load(pool, base); state !== POOL_SLOT.GO; state = Atomics.load(pool, base)) {
    Atomics.wait(pool, base, state);
  }
  const tid = pool[base + 1];
  try {
    const instance = new WebAssembly.Instance(init.module, imports(init, call));
    (instance.exports.wasi_thread_start as (tid: number, arg: number) => void)(tid, pool[base + 2]);
  } catch (error) {
    // Ловушка потока не доходит до главного: он ждёт в Atomics.wait. Сообщаем сами.
    if (!(error instanceof ProcessExit)) post({ kind: 'trap', tid, error: String((error as Error)?.stack ?? error) });
  }
}

self.onmessage = ({ data }: MessageEvent<ThreadInit>) => {
  const call = kernelCaller(data.channel);
  if (data.role === 'main') runMain(data, call);
  else runPooled(data, call);
};
