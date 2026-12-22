import { tr } from '@/i18n';
import { runWasi, WasiAborted, type WasiResult, type WasiRun } from './wasi/runWasi';
import { LOCAL_PATHS } from './packArgs';

const WORK = '/parallel/';
const CACHE = LOCAL_PATHS.cacheDir + '/';

// Dispatch with bounded concurrency. Ordering is determined by the Rust shortlist,
// never by which worker happens to finish first.
export async function independentPack(run: WasiRun, onActive?: (count: number) => void): Promise<WasiResult> {
  if (run.signal?.aborted) throw new WasiAborted();
  const started = performance.now();
  const stop = new AbortController();
  const cancel = () => stop.abort();
  run.signal?.addEventListener('abort', cancel, { once: true });
  const files = { ...run.files };
  const common = {
    ...run,
    threads: 1,
    signal: stop.signal,
    dirs: [...run.dirs, '/parallel'],
    env: { ...run.env, RAYON_NUM_THREADS: '1' },
  };
  let active = 0;
  let completed = 0;
  const scores: WasiRun['files'] = {};
  const report = (event: object) => run.onOutput(2, JSON.stringify(event) + '\n');
  async function part(task: 'class' | 'turns' | 'screen', index: number, expected: string) {
    if (stop.signal.aborted) throw new WasiAborted();
    active++;
    onActive?.(active);
    const messages: string[] = [];
    try {
      const result = await runWasi(
        {
          ...common,
          files,
          collect: [WORK + expected, CACHE],
          env: { ...common.env, GOAT_WORKER_TASK: task, GOAT_WORKER_INDEX: String(index) },
          onOutput: (fd, text) => {
            messages.push(text);
            if (task === 'class' && index === 0) run.onOutput(fd, text);
          },
        },
        true
      );
      if (result.code !== 0 || !result.files[WORK + expected]) {
        const error = messages
          .join('')
          .split('\n')
          .reverse()
          .find((line) => line.startsWith('error:'));
        throw new Error(error?.slice(6).trim() || result.traps[0] || tr('Расчёт в браузере не удался'));
      }
      if (task === 'screen') {
        scores[WORK + expected] = result.files[WORK + expected];
        delete result.files[WORK + expected];
      }
      Object.assign(files, result.files);
    } finally {
      active--;
      if (!stop.signal.aborted) onActive?.(active);
    }
  }

  try {
    // All workers get read-only snapshots, never a shared mutable filesystem.
    await Promise.all([part('class', 0, 'base-0'), part('class', 1, 'base-1')]);
    if (run.args.includes('--orientation') && run.args.includes('auto')) {
      const status = (detail: object) => report({ event: 'stage', stage: 'orientation', detail });
      status({ phase: 'estimate' });
      await part('turns', 0, 'turns');
      const angles: number[] = JSON.parse(new TextDecoder().decode(files[WORK + 'turns']));
      let next = 0;
      const lane = async () => {
        while (next < angles.length) {
          const index = next++;
          await part('screen', index, 'score-' + index);
          status({ phase: 'parallel', step: ++completed, steps: angles.length });
        }
      };
      status({ phase: 'parallel', step: 0, steps: angles.length });
      await Promise.all(Array.from({ length: Math.min(run.threads, angles.length) }, lane));
      Object.assign(files, scores);
    }
    // One deterministic solve owns validation, final layout, timing and assembly.
    onActive?.(1);
    const final = await runWasi({ ...common, files }, true);
    return { ...final, seconds: (performance.now() - started) / 1000 };
  } finally {
    stop.abort();
    run.signal?.removeEventListener('abort', cancel);
    onActive?.(0);
  }
}
