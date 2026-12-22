export type Execution = { mode: 'single' | 'shared' | 'workers'; threads: number };
export type Device = { cpus: number; shared: boolean; memory?: number };
export const THREAD_KEY = 'goat.pack.threads.v1';

export function device(): Device {
  const nav = globalThis.navigator as (Navigator & { deviceMemory?: number }) | undefined;
  return {
    cpus: Math.max(1, Math.floor(nav?.hardwareConcurrency || 1)),
    shared: globalThis.crossOriginIsolated === true && typeof SharedArrayBuffer !== 'undefined',
    memory: nav?.deviceMemory,
  };
}

export function preference(): number | null {
  try {
    const n = Number(localStorage.getItem(THREAD_KEY));
    return Number.isInteger(n) && n >= 1 && n <= 16 ? n : null;
  } catch {
    return null;
  }
}

export function threadPlan(hardware: Device, requested: number | null, autoOrient: boolean, free: boolean) {
  // Separate workers own separate meshes and linear heaps. There are only two
  // base rotations; angle search can also distribute the independent trials.
  const angleLimit = Math.min(hardware.cpus, (hardware.memory ?? 8) >= 8 ? 4 : 2);
  const workerLimit = autoOrient ? angleLimit : 2;
  const max = Math.min(hardware.cpus, hardware.shared ? 16 : free ? workerLimit : 1);
  const automatic = Math.min(max, hardware.shared ? 8 : workerLimit);
  const threads = requested && Number.isInteger(requested) && requested > 0 ? Math.min(max, requested) : automatic;
  const execution: Execution = { threads, mode: threads === 1 ? 'single' : hardware.shared ? 'shared' : 'workers' };
  return { execution, max, automatic, angleLimit };
}
