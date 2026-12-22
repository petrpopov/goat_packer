import { expect, test } from 'bun:test';
import { threadPlan } from '../src/compute/threads';
import { independentPack } from '../src/compute/parallel';
import { WasiAborted, type WasiRun } from '../src/compute/wasi/runWasi';
import { stepLabel } from '../src/utils/stageDetail';

test('shared memory defaults to a pool and respects the CPU count and safety limit', () => {
  const laptop = { shared: true, cpus: 14 };
  expect(threadPlan(laptop, null, false, true).execution).toEqual({ mode: 'shared', threads: 8 });
  expect(threadPlan(laptop, 14, true, true).execution.threads).toBe(14);
  expect(threadPlan({ ...laptop, cpus: 32 }, 33, true, true).max).toBe(16);
  expect(threadPlan({ ...laptop, cpus: 2 }, null, false, true).execution).toEqual({ mode: 'shared', threads: 2 });
  expect(threadPlan(laptop, 1, true, true).execution.mode).toBe('single');
});
test('independent workers handle non-isolated Chrome, smaller devices and manual limits', () => {
  const chrome = { shared: false, cpus: 14, memory: 8 };
  expect(threadPlan(chrome, null, false, true).execution).toEqual({ mode: 'workers', threads: 2 });
  expect(threadPlan(chrome, null, true, true).execution).toEqual({ mode: 'workers', threads: 4 });
  expect(threadPlan(chrome, 3, true, true).execution.threads).toBe(3);
  expect(threadPlan(chrome, 4, false, true).execution.threads).toBe(2);
  expect(threadPlan(chrome, 1, true, true).execution.mode).toBe('single');
  expect(threadPlan({ ...chrome, memory: 4 }, 4, true, true).execution.threads).toBe(2);
  expect(threadPlan({ ...chrome, cpus: 1 }, null, true, true).execution.mode).toBe('single');
  expect(threadPlan(chrome, 4, true, false).execution.mode).not.toBe('workers');
  expect(stepLabel('orientation', { phase: 'parallel', step: 2, steps: 4 })).toContain('2');
});
test('pre-cancelled jobs never spin up any worker', async () => {
  const abort = new AbortController();
  abort.abort();
  const active: number[] = [];
  await expect(independentPack({ signal: abort.signal } as WasiRun, (n) => active.push(n))).rejects.toBeInstanceOf(
    WasiAborted
  );
  expect(active).toEqual([]);
});
