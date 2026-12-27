// Exercise browser-only conversions in isolated workers, not CLI subprocesses.
import { readFileSync } from 'node:fs';
import { strict as assert } from 'node:assert';
import { unzipSync, strFromU8 } from 'fflate';
import { localPackArgs, LOCAL_PATHS } from './src/compute/packArgs';
import { stlTemplate } from './src/compute/stlTemplate';
import { scheduleArgs, scheduleInfo, schedulePaths } from './src/compute/schedule';
import { runWasi } from './src/compute/wasi/runWasi';

const read = (name) => new Uint8Array(readFileSync('public/free/' + name));
const catalog = JSON.parse(strFromU8(read('catalog.json')));
const sources = catalog.profiles.find((p) => p.id === 'snapmaker_u1');
const profile = new TextEncoder().encode(JSON.stringify(catalog.packer[sources.id]));
const form = new FormData();
for (const [k, v] of Object.entries({
  layout: 'dense',
  clearance: '0.7',
  turnaroundMin: '10',
  prepMin: '10',
  dayStart: '10:00',
  nightStart: '23:00',
  horizonEnd: '34:00',
}))
  form.set(k, v);
const corners = [
  [0, 0, 0],
  [64, 0, 0],
  [64, 48, 0],
  [0, 48, 0],
  [0, 0, 4],
  [64, 0, 4],
  [64, 48, 4],
  [0, 48, 4],
];
const sides = [
  [0, 2, 1],
  [0, 3, 2],
  [4, 5, 6],
  [4, 6, 7],
  [0, 1, 5],
  [0, 5, 4],
  [1, 2, 6],
  [1, 6, 5],
  [2, 3, 7],
  [2, 7, 6],
  [3, 0, 4],
  [3, 4, 7],
];
const stl =
  'solid demo\n' +
  sides
    .map(
      (f) =>
        'facet normal 0 0 0\nouter loop\n' +
        f.map((i) => 'vertex ' + corners[i].join(' ')).join('\n') +
        '\nendloop\nendfacet'
    )
    .join('\n') +
  '\nendsolid demo\n';
async function run(binary, args, files, collect) {
  const result = await runWasi(
    {
      module: new WebAssembly.Module(read(binary)),
      args,
      env: { GOAT_LOG_FORMAT: 'json', RAYON_NUM_THREADS: '1' },
      threads: 1,
      dirs: ['/job', '/job/work', '/cache', '/out'],
      files: { ...files, [LOCAL_PATHS.profile]: profile },
      collect,
      onOutput: (_, s) => {
        if (s.startsWith('error:')) process.stderr.write(s);
      },
      signal: AbortSignal.timeout(60000),
    },
    true
  );
  assert.equal(result.code, 0);
  return result.files;
}
const packed = await run(
  'single.wasm',
  localPackArgs(form, true),
  {
    [LOCAL_PATHS.stl]: new TextEncoder().encode(stl),
    [LOCAL_PATHS.template]: stlTemplate(sources),
  },
  [LOCAL_PATHS.output, LOCAL_PATHS.report]
);
const plate = packed[LOCAL_PATHS.output];
const project = unzipSync(plate);
assert.equal(JSON.parse(strFromU8(project['Metadata/project_settings.config'])).printer_model, 'Snapmaker U1');
assert.ok(JSON.parse(strFromU8(packed[LOCAL_PATHS.report])).object_count > 1);
const result = await run('schedule.wasm', scheduleArgs(form), { [LOCAL_PATHS.input]: plate }, ['/out/']);
const schedule = scheduleInfo(result[schedulePaths.report]);
assert.ok(schedule.jobs.length && schedule.plates.length && schedule.totalObjects > 0);
assert.ok(result[schedulePaths.csv].length > 0);
const multi = unzipSync(result[schedulePaths.plates]);
assert.equal(strFromU8(multi['Metadata/model_settings.config']).match(/<plate>/g)?.length, schedule.plates.length);
console.log('STL → 3MF → schedule: %d batches, %d distinct plates', schedule.jobs.length, schedule.plates.length);

// Compare an actual multi-wave, independent-worker search with ordinary single-threaded WASM.
const { independentPack } = await import('./src/compute/parallel');
form.set('autoOrient', 'true');
const turnArgs = [...localPackArgs(form), '--resolutions', '1,0.8'];
const messages = [];
const turnInput = {
  module: new WebAssembly.Module(read('single.wasm')),
  args: turnArgs,
  env: { GOAT_LOG_FORMAT: 'json', RAYON_NUM_THREADS: '1' },
  threads: 2,
  dirs: ['/job', '/job/work', '/cache'],
  files: { [LOCAL_PATHS.input]: read('goat-tag.3mf'), [LOCAL_PATHS.profile]: profile },
  collect: [LOCAL_PATHS.output, LOCAL_PATHS.report, '/cache/'],
  onOutput: (_fd, text) => messages.push(text),
  signal: AbortSignal.timeout(120000),
};
const active = [];
const parallel = await independentPack(turnInput, (n) => active.push(n));
assert.equal(parallel.code, 0);
assert.equal(Math.max(...active), 2);
assert.equal(active.at(-1), 0);
assert.ok(!Object.keys(parallel.files).some((p) => p.startsWith('/parallel/')));
// A layout must not dispatch a worker message for every coordinate and comma.
assert.ok(messages.some((text) => text.includes('"event":"layout"') && text.includes('"placements"')));
const waves = messages.join('').split('\n').filter((s) => s.startsWith('{')).map((s) => JSON.parse(s));
assert.ok(waves.some((e) => e.stage === 'packing' && e.detail?.phase === 'parallel' && e.detail.steps === 4));
const serial = await runWasi({ ...turnInput, threads: 1 }, true);
assert.equal(serial.code, 0);
assert.deepEqual(parallel.files[LOCAL_PATHS.output], serial.files[LOCAL_PATHS.output]);
// A screen result enters the final worker as an input. It is still new
// to IndexedDB, which only receives the files returned to this caller.
const cache = (files) => Object.keys(files).filter((p) => p.startsWith('/cache/')).sort();
assert.ok(cache(serial.files).length > 2);
assert.deepEqual(cache(parallel.files), cache(serial.files));
const warm = await independentPack({
  ...turnInput,
  files: { ...turnInput.files, ...Object.fromEntries(cache(parallel.files).map((p) => [p, parallel.files[p]])) },
});
assert.equal(warm.code, 0);
assert.deepEqual(warm.files[LOCAL_PATHS.output], serial.files[LOCAL_PATHS.output]);
assert.deepEqual(cache(warm.files), []);
assert.equal(JSON.parse(strFromU8(warm.files[LOCAL_PATHS.report])).pack_cached, true);
form.delete('autoOrient');
form.set('extraRotationDeg', '60');
form.set('orientationDeg', '35');
const four = {
  ...turnInput,
  args: [...localPackArgs(form), '--resolution', '1', '--max-objects', '6'],
  signal: AbortSignal.timeout(120000),
};
const activeFour = [];
const fourParallel = await independentPack(four, (n) => activeFour.push(n));
const fourSerial = await runWasi({ ...four, threads: 1 }, true);
assert.equal(Math.max(...activeFour), 2);
assert.equal(fourParallel.code, 0);
assert.equal(fourSerial.code, 0);
assert.deepEqual(fourParallel.files[LOCAL_PATHS.output], fourSerial.files[LOCAL_PATHS.output]);
const fourReport = JSON.parse(strFromU8(fourParallel.files[LOCAL_PATHS.report]));
assert.deepEqual(fourReport.class_counts.map((c) => c.rotation_deg), [35, 215, 95, 275]);
const stop = new AbortController();
const cancelled = independentPack({ ...turnInput, signal: stop.signal });
stop.abort();
await assert.rejects(cancelled);
console.log('Independent workers: auto rotation matches serial 3MF; cancellation passed');
