// Run from frontend/ after the Free assets have been built. Uses the real WASI filesystem.
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { strict as assert } from 'node:assert';
import { unzipSync, strFromU8 } from 'fflate';
import { mount, collectFiles, dispatch } from './src/compute/wasi/filesystem';
import { runMain } from './src/compute/wasi/program';
import { LOCAL_PATHS as paths, localPackArgs } from './src/compute/packArgs';

// Vite copies all of public/, including ignored files left by previous builds.
const allowedModels = ['free/goat-tag.3mf', 'free/schedule-sample.3mf'];
for (const name of readdirSync('public', { recursive: true })) {
  if (/\.(3mf|stl|obj|glb|gltf|model)(\.gz)?$/i.test(name)) {
    assert.ok(allowedModels.includes(name), `Unexpected public model: ${name}`);
  }
}

const data = (name) => new Uint8Array(readFileSync('public/free/' + name));
const form = new FormData();
form.set('clearance', '0.7');
form.set('layout', 'dense');
const catalog = JSON.parse(strFromU8(data('catalog.json')));
const job = {
  module: new WebAssembly.Module(data('single.wasm')),
  memory: new WebAssembly.Memory({ initial: 1024, maximum: 65536 }),
  args: localPackArgs(form),
  env: { RAYON_NUM_THREADS: '1', GOAT_LOG_FORMAT: 'json' },
  poolSize: 0,
  dirs: [paths.workDir, paths.cacheDir],
  files: {
    [paths.input]: data('goat-tag.3mf'),
    [paths.profile]: new TextEncoder().encode(JSON.stringify(catalog.packer.snapmaker_u1)),
  },
  collect: ['/job/'],
};
let code, files;
globalThis.postMessage = (m) => {
  if (m.kind === 'output' && m.text.startsWith('error:')) process.stderr.write(m.text);
  if (m.kind === 'trap') throw Error(m.error);
  if (m.kind === 'done') code = m.code;
  if (m.kind === 'files') files = m.files;
};
mount(job);
runMain(job, dispatch);
collectFiles(job);
assert.equal(code, 0);
const report = JSON.parse(strFromU8(files[paths.report]));
const archive = unzipSync(files[paths.output]);
assert.ok(report.object_count > 1);
assert.equal(report.target_slicer, 'Snapmaker Orca 2.4.0');
assert.equal(strFromU8(archive['3D/3dmodel.model']).match(/<item\s/g)?.length, report.object_count);
console.log('Snapmaker U1: %d copies, valid 3MF archive', report.object_count);

// Reuse the verified WASM output for /schedule instead of maintaining a second model.
const schedulePath = 'public/free/schedule-sample.3mf';
if (process.argv.includes('--write-schedule-sample') || !existsSync(schedulePath)) {
  writeFileSync(schedulePath, files[paths.output]);
}
const tag = unzipSync(job.files[paths.input]);
const schedSample = unzipSync(data('schedule-sample.3mf'));
assert.equal(strFromU8(schedSample['3D/3dmodel.model']).match(/<item\s/g)?.length, report.object_count);
const mesh = '3D/Objects/mesh.model';
assert.match(strFromU8(tag['Metadata/model_settings.config']), /value="Goat Tag"/);
assert.deepEqual(schedSample[mesh], tag[mesh], 'Schedule must use the public tag mesh');
for (const sample of [tag, schedSample]) {
  for (const [name, content] of Object.entries(sample)) {
    if (name.endsWith('.model') || name.endsWith('.config')) {
      assert.doesNotMatch(strFromU8(content), /\/Users\/|\/Volumes\/|koza|low-poly/i, `Private metadata in ${name}`);
    }
  }
}
console.log('Free: schedule sample uses the public tag mesh');

// Free must never fall back to a portal request, even with a stale server preference.
const { standalone, serverMode, api, serverApi } = await import('./src/api/http');
const { detectProfile, fetchProfiles, fetchPackerProfile } = await import('./src/api/services');
assert.equal(standalone, true);
assert.equal(serverMode, false);
let requests = 0;
globalThis.fetch = async (url) => {
  requests++;
  assert.equal(url, '/free/catalog.json');
  return Response.json(catalog);
};
const profiles = await fetchProfiles();
const sample = new File([job.files[paths.input]], 'sample.3mf');
assert.equal((await detectProfile(sample, profiles)).profileId, 'snapmaker_u1');
assert.deepEqual(await fetchPackerProfile('snapmaker_u1', null), job.files[paths.profile]);
await assert.rejects(api.postForm('/pack/jobs', form), { code: 'OFFLINE' });
await assert.rejects(serverApi.putFile('/uploads', sample));
assert.equal(requests, 1);
console.log('Free: local detection, cached catalog, both upload paths blocked');
