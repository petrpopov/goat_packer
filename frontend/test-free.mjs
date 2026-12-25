// Run from frontend/ after the Free assets have been built. Uses the real WASI filesystem.
import { readFileSync } from 'node:fs';
import { strict as assert } from 'node:assert';
import { unzipSync, strFromU8 } from 'fflate';
import { mount, collectFiles, dispatch } from './src/compute/wasi/filesystem';
import { runMain } from './src/compute/wasi/program';
import { LOCAL_PATHS as paths, localPackArgs } from './src/compute/packArgs';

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

// Verify the 3D tree-support demo sample: IP-safe, <250 KB, and packs cleanly in WASM.
const supportsBytes = data('goat-demo-supports.3mf');
assert.ok(supportsBytes.length < 250 * 1024, `goat-demo-supports.3mf too large: ${supportsBytes.length}`);
const supportsArchive = unzipSync(supportsBytes);
const supportsMesh = strFromU8(supportsArchive['3D/Objects/mesh.model']);
const triCount = supportsMesh.match(/<triangle\s/g)?.length ?? 0;
assert.ok(triCount >= 800 && triCount <= 2000, `Expected 800..2000 tris, got ${triCount}`);
assert.ok(!supportsMesh.includes('paint_color') && !supportsMesh.includes('mmu_segmentation'), 'Paint attributes must be stripped');
for (const [name, content] of Object.entries(supportsArchive)) {
  if (name.endsWith('.model') || name.endsWith('.config')) {
    const text = strFromU8(content);
    assert.ok(!text.includes('/Users/') && !text.toLowerCase().includes('koza'), `Private metadata leaked in ${name}`);
  }
}
const supportsJob = {
  module: job.module,
  memory: new WebAssembly.Memory({ initial: 1024, maximum: 65536 }),
  args: localPackArgs(form),
  env: { RAYON_NUM_THREADS: '1', GOAT_LOG_FORMAT: 'json' },
  poolSize: 0,
  dirs: [paths.workDir, paths.cacheDir],
  files: {
    [paths.input]: supportsBytes,
    [paths.profile]: job.files[paths.profile],
  },
  collect: ['/job/'],
};
let supportsCode, supportsFiles;
globalThis.postMessage = (m) => {
  if (m.kind === 'output' && m.text.startsWith('error:')) process.stderr.write(m.text);
  if (m.kind === 'trap') throw Error(m.error);
  if (m.kind === 'done') supportsCode = m.code;
  if (m.kind === 'files') supportsFiles = m.files;
};
mount(supportsJob);
runMain(supportsJob, dispatch);
collectFiles(supportsJob);
assert.equal(supportsCode, 0);
const supportsReport = JSON.parse(strFromU8(supportsFiles[paths.report]));
const supportsOut = unzipSync(supportsFiles[paths.output]);
assert.ok(supportsReport.object_count > 1);
assert.equal(supportsReport.target_slicer, 'Snapmaker Orca 2.4.0');
assert.equal(strFromU8(supportsOut['3D/3dmodel.model']).match(/<item\s/g)?.length, supportsReport.object_count);
console.log('Snapmaker U1 (3D tree supports, %d tris): %d copies, valid 3MF archive', triCount, supportsReport.object_count);

// Verify schedule-sample.3mf is a valid pre-packed multi-copy 3MF.
const schedSample = unzipSync(data('schedule-sample.3mf'));
assert.ok((strFromU8(schedSample['3D/3dmodel.model']).match(/<item\s/g)?.length ?? 0) > 1);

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
