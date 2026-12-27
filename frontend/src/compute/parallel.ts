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
  const scores: WasiRun['files'] = {};
  const report = (event: object) => run.onOutput(2, JSON.stringify(event) + '\n');
  async function part(task: 'class' | 'turns' | 'screen' | 'level' | 'other', index: number, expected: string) {
    if (stop.signal.aborted) throw new WasiAborted();
    active++;
    onActive?.(active);
    const messages: string[] = [];
    try {
      const result = await runWasi(
        {
          ...common,
          files,
          collect: [
            WORK + expected,
            CACHE,
            ...(task === 'class' && index === 0 ? [WORK + 'turns', WORK + 'levels'] : []),
          ],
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
      if (task === 'screen' || task === 'level' || task === 'other') {
        scores[WORK + expected] = result.files[WORK + expected];
        delete result.files[WORK + expected];
      }
      Object.assign(files, result.files);
    } finally {
      active--;
      if (!stop.signal.aborted) onActive?.(active);
    }
  }

  async function wave(stage: 'packing' | 'orientation', steps: number, work: (i: number) => Promise<void>) {
    let next = 0;
    let completed = 0;
    const status = () => report({ event: 'stage', stage, detail: { phase: 'parallel', step: completed, steps } });
    const lane = async () => {
      while (next < steps) {
        await work(next++);
        ++completed;
        status();
      }
    };
    if (steps) status();
    await Promise.all(Array.from({ length: Math.min(run.threads, steps) }, lane));
    Object.assign(files, scores);
  }

  try {
    // All workers get read-only snapshots, never a shared mutable filesystem.
    const rotations = run.args.indexOf('--rotations');
    const classes = rotations < 0 ? 2 : run.args[rotations + 1].split(',').length;
    let nextClass = 0;
    const prepare = async () => {
      while (nextClass < classes) {
        const index = nextClass++;
        await part('class', index, 'base-' + index);
      }
    };
    await Promise.all(Array.from({ length: Math.min(classes, run.threads) }, prepare));
    let sides = 1;
    if (files[WORK + 'turns'] || (run.args.includes('--orientation') && run.args.includes('auto'))) {
      report({ event: 'stage', stage: 'orientation', detail: { phase: 'estimate' } });
      if (!files[WORK + 'turns']) await part('turns', 0, 'turns');
      const turns: number[] = JSON.parse(new TextDecoder().decode(files[WORK + 'turns']));
      await wave('orientation', turns.length, (index) => part('screen', index, 'score-' + index));
      if (turns.length) sides = 2;
    }
    if (files[WORK + 'levels']) {
      const levels: number[] = JSON.parse(new TextDecoder().decode(files[WORK + 'levels']));
      await wave('packing', levels.length * sides, async (index) => {
        // Start slow fine grids first. Rust folds results in ladder order,
        // independent of arrival time. A failed speculative level can be
        // recomputed by the coordinator; cancellation still stops the job.
        const level = levels.length - Math.floor(index / sides) - 1;
        const task = index % sides === 0 ? 'level' : 'other';
        try {
          await part(task, level, task + '-' + level);
        } catch (error) {
          if (stop.signal.aborted) throw error;
        }
      });
    }
    // One deterministic solve owns validation, final layout, timing and assembly.
    onActive?.(1);
    const final = await runWasi({ ...common, files }, true);
    // The coordinator's filesystem omits immutable inputs. Entries made
    // by earlier workers are inputs there, but not in the caller's cache.
    // Return just the new entries, never the transient /parallel/ files.
    if (final.code === 0) {
      for (const [path, bytes] of Object.entries(files)) {
        if (path.startsWith(CACHE) && !(path in run.files) && run.collect.some((prefix) => path.startsWith(prefix))) {
          final.files[path] ??= bytes;
        }
      }
    }
    return { ...final, seconds: (performance.now() - started) / 1000 };
  } finally {
    stop.abort();
    run.signal?.removeEventListener('abort', cancel);
    onActive?.(0);
  }
}
