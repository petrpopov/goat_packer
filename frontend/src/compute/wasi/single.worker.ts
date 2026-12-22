import { mount, collectFiles, dispatch } from './filesystem';
import { runMain } from './program';
import type { WasiRun } from './runWasi';

// No shared memory or Atomics: the program and its filesystem live in one worker.
export type SingleInit = Omit<WasiRun, 'signal' | 'onOutput'>;
self.onmessage = ({ data }: MessageEvent<SingleInit>) => {
  const memory = new WebAssembly.Memory({ initial: 1024, maximum: 65_536 });
  const init = { ...data, memory, poolSize: 0 };
  mount(init);
  runMain(init, dispatch);
  collectFiles(init);
};
