import { expect, spyOn, test } from 'bun:test';
import * as store from '../src/compute/localStore';
import * as packer from '../src/compute/packer';
import { localJobStatus, localParamsView, startLocalPack } from '../src/compute/localJobs';
import { LOCAL_PATHS } from '../src/compute/packArgs';
import type { PrinterProfile } from '../src/api/types';

test('polling during a cache write cannot freeze the final scene with just one model', async () => {
  const started = Promise.withResolvers<void>();
  const resume = Promise.withResolvers<void>();
  const finished = Promise.withResolvers<void>();
  let saved: store.LocalJobRecord | null = null;
  const spies = [
    spyOn(store, 'saveLocalJob').mockImplementation(async (record) => {
      saved = record;
      if (record.finishedAt) finished.resolve();
    }),
    spyOn(store, 'loadLocalJob').mockImplementation(async () => saved),
    spyOn(store, 'loadPackerCache').mockResolvedValue({}),
    spyOn(store, 'savePackerCache').mockImplementation(async () => {
      started.resolve();
      await resume.promise;
      throw new Error('cache quota');
    }),
    spyOn(packer, 'runPacker').mockImplementation(async ({ onOutput }) => {
      onOutput(2, '{"event":"stage","stage":"packing"}\n');
      onOutput(2, '{"event":"layout","objects":2,"placements":[[2,3,0],[4,5,180]]}\n');
      return {
        code: 0,
        seconds: 1,
        memoryBytes: 0,
        files: {
          [LOCAL_PATHS.report]: new TextEncoder().encode('{"object_count":2}'),
          [LOCAL_PATHS.output]: new Uint8Array([1, 2, 3]),
        },
        traps: [],
      };
    }),
  ];
  try {
    const form = new FormData();
    const id = startLocalPack({
      file: new File(['project'], 'assembly.3mf'),
      profile: { id: 'test' } as PrinterProfile,
      params: localParamsView(form),
      form,
      execution: { mode: 'workers', threads: 2 },
      packerProfile: new Uint8Array(),
    });
    await started.promise;
    const pending = await localJobStatus(id);
    resume.resolve();
    await finished.promise;
    const done = await localJobStatus(id);
    expect(pending?.status).toBe('RUNNING');
    expect(done?.status).toBe('SUCCEEDED');
    expect(done?.layout?.placements).toHaveLength(2);
    expect(done?.stage).not.toBeNull();
    expect(done?.finishedAt).toBeTruthy();
    expect(done?.artifacts.map((a) => a.name)).toContain('log.txt');
  } finally {
    resume.resolve();
    for (const spy of spies) spy.mockRestore();
  }
});
