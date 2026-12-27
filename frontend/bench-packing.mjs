// Opt-in local regression check. Load the same WASM, profile and isolated
// workers as Free. No private inputs, outputs or measurements enter public/.
// Run from frontend/: VITE_STANDALONE=true bun bench-packing.mjs /path/to/cases.json
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { strFromU8, unzipSync } from 'fflate';
import { independentPack } from './src/compute/parallel';
import { localPackArgs, LOCAL_PATHS as paths } from './src/compute/packArgs';
import { parseMeasurements } from './src/compute/measurements';
import { detectInBrowser } from './src/utils/projectDetection';

const manifest = process.argv[2];
assert(manifest, 'Expected a corpus JSON file');
const read = (file) => new Uint8Array(readFileSync(file));
const relative = (file) => resolve(dirname(manifest), file);
const config = JSON.parse(strFromU8(read(manifest)));
assert(Array.isArray(config.cases) && config.cases.length, 'Empty corpus');
const catalog = JSON.parse(strFromU8(read('public/free/catalog.json')));
const module = new WebAssembly.Module(read('public/free/single.wasm'));
const measurements = {};
if (config.measurements) {
  const library = parseMeasurements(strFromU8(read(relative(config.measurements))));
  for (const [name, bytes] of Object.entries(library)) measurements[paths.cacheDir + '/' + name] = bytes;
}

// Supported slicer project format only. File names and the total over a
// multi-plate project are both unreliable single-plate reference counts.
function countPlate(archive) {
  const core = '3D/3dmodel.model';
  const meta = 'Metadata/model_settings.config';
  const entries = unzipSync(archive, { filter: (entry) => [core, meta].includes(entry.name) });
  const items = strFromU8(entries[core]).match(/<item\b/g)?.length ?? 0;
  const plates = [...strFromU8(entries[meta]).matchAll(/<plate\b[^>]*>([\s\S]*?)<\/plate>/g)];
  const counts = plates.map((p) => p[1].match(/<model_instance\b/g)?.length ?? 0);
  assert(items > 0 && counts.reduce((x, y) => x + y, 0) === items, 'Inconsistent 3MF object counts');
  return Math.max(...counts);
}

async function check(entry, index) {
  const reference = entry.reference ? countPlate(read(relative(entry.reference))) : 0;
  if (entry.minimum !== undefined) assert(Number.isInteger(entry.minimum) && entry.minimum > 0, 'Invalid minimum');
  const minimum = Math.max(reference, entry.minimum ?? 0);
  assert(Number.isInteger(minimum) && minimum > 0, 'Specify a positive minimum or reference');
  const input = read(relative(entry.file));
  if (entry.pristine) {
    assert(!entry.measured && entry.angle === undefined && !entry.extraRotationDeg && entry.towerWidth === undefined,
      'A pristine run must use automatic settings');
    const embedded = unzipSync(input, {filter: ({name}) => name === 'Metadata/goat_measured_supports.json'});
    assert.equal(Object.keys(embedded).length, 0, 'Use an unmodified input, not a measured 3MF');
  }
  const detected = await detectInBrowser(new File([input], 'input.3mf'), catalog.profiles, true);
  const profile = catalog.packer[detected.profileId];
  assert(profile, 'Printer not detected');
  if (entry.profile) assert.equal(profile.id, entry.profile);
  const form = new FormData();
  form.set('clearance', '0.7');
  form.set('layout', 'dense');
  if (entry.angle !== undefined) form.set('orientationDeg', String(entry.angle));
  else if (!entry.extraRotationDeg) form.set('autoOrient', 'true');
  if (entry.extraRotationDeg) form.set('extraRotationDeg', String(entry.extraRotationDeg));
  const files = {
    ...(entry.pristine ? {} : measurements),
    [paths.input]: input,
    [paths.profile]: new TextEncoder().encode(JSON.stringify(profile)),
  };
  let first;
  for (const warm of [false, true]) {
    const run = await independentPack({
      module,
      files,
      args: localPackArgs(form, false, !entry.pristine && !!config.measurements),
      threads: form.has('autoOrient') ? 4 : 2,
      env: { GOAT_LOG_FORMAT: 'json', RUST_MIN_STACK: '8388608' },
      dirs: [paths.workDir, paths.cacheDir],
      collect: [paths.output, paths.report, paths.cacheDir + '/'],
      onOutput: () => {},
      signal: AbortSignal.timeout(900000),
    });
    assert.equal(run.code, 0, run.traps.join('; ') || 'WASM packing failed');
    const report = JSON.parse(strFromU8(run.files[paths.report]));
    const plate = run.files[paths.output];
    const count = countPlate(plate);
    assert.equal(report.profile, profile.id);
    assert.equal(report.object_count, count);
    assert.equal(report.clearance_mm, 0.7);
    assert.equal(report.final_sliced, false);
    if (entry.measured) assert.equal(report.support_source, 'saved_probe');
    if (entry.pristine) {
      assert.equal(report.support_source, 'model');
      assert.equal(report.pack_cached, warm, 'Expected a cold run followed by a cache hit');
      if (report.auto_tower_width_mm != null) {
        const name = 'Metadata/project_settings.config';
        const raw = unzipSync(plate, { filter: (e) => e.name === name })[name];
        assert.equal(Number(JSON.parse(strFromU8(raw)).prime_tower_width), report.auto_tower_width_mm);
      }
    }
    if (entry.extraRotationDeg) assert.equal(report.class_counts.length, 4);
    console.log(
      JSON.stringify({
        index,
        label: entry.label,
        printer: profile.id,
        count,
        minimum,
        warm,
        seconds: run.seconds,
        source: report.support_source,
        angle: report.orientation?.turn_deg,
        towerWidth: report.auto_tower_width_mm,
        sha256: createHash('sha256').update(plate).digest('hex'),
      })
    );
    assert(count >= minimum, 'Below reference count');
    if (warm) {
      assert(report.pack_cached, 'Expected a warm pack');
      assert(Buffer.from(first).equals(plate), 'Cache hit changed the assembled 3MF');
      assert(!Object.keys(run.files).some((p) => p.startsWith(paths.cacheDir + '/')), 'Repeated cache work');
    } else {
      first = plate;
      for (const [key, value] of Object.entries(run.files)) {
        if (key.startsWith(paths.cacheDir + '/')) files[key] = value;
      }
    }
  }
}

for (const [index, entry] of config.cases.entries()) {
  await check(entry, index).catch((err) => {
    throw Error('Packing case ' + index + ': ' + err.message);
  });
}
