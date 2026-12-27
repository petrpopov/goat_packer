import { computeAsset } from './asset';
import { standalone } from '@/api/http';
import { type WasiResult, type WasiRun, runWasi } from './wasi/runWasi';
import { independentPack } from './parallel';
import { device, threadPlan, type Execution } from './threads';

const modules = new Map<string, Promise<WebAssembly.Module>>();
export function packerModule(shared: boolean): Promise<WebAssembly.Module> {
  const url = computeAsset(shared ? '/wasm/packer.wasm' : '/free/single.wasm');
  const module =
    modules.get(url) ??
    WebAssembly.compileStreaming(fetch(url)).catch((error: unknown) => {
      modules.delete(url);
      throw error;
    });
  modules.set(url, module);
  return module;
}

export function localThreads(): number {
  return threadPlan(device(), null, false, standalone).automatic;
}

export type PackerRun = Omit<WasiRun, 'module' | 'env' | 'threads'> & {
  execution?: Execution;
  onActive?: (count: number) => void;
};

export async function runPacker({ execution, onActive, ...run }: PackerRun): Promise<WasiResult> {
  const plan = execution ?? threadPlan(device(), null, run.args.includes('auto'), standalone).execution;
  // The self-hosted portal only ships the shared WASM binary (Rayon may use a pool of one).
  const shared = !standalone || plan.mode === 'shared';
  const input: WasiRun = {
    ...run,
    module: await packerModule(shared),
    threads: plan.threads,
    env: { RAYON_NUM_THREADS: String(plan.threads), RUST_MIN_STACK: '8388608', GOAT_LOG_FORMAT: 'json' },
  };
  if (plan.mode === 'workers') return independentPack(input, onActive);
  return runWasi(input, !shared);
}
