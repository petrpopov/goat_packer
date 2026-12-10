import { describe, expect, test } from 'bun:test';
import { strToU8, zipSync } from 'fflate';
import type { PrinterProfile } from '../src/api/types';
import { benchmarkSeconds } from '../src/compute/benchmark';
import { JOB_PER_BENCHMARK, WASM_JOB_FACTOR, type ServerCompute, placeEstimate } from '../src/compute/estimate';
import { packInfo } from '../src/compute/localJobs';
import { LocalProgress } from '../src/compute/localProgress';
import { LOCAL_PATHS, localPackArgs } from '../src/compute/packArgs';
import { bedExclusions, detectInBrowser, matchProfile, projectBed } from '../src/utils/projectDetection';

const server = (patch: Partial<ServerCompute> = {}): ServerCompute => ({
  threadsPerJob: 2,
  benchmarkSeconds: 1.7,
  medianJobSeconds: 65,
  samples: 12,
  queue: { waiting: 0, running: 0, slots: 1 },
  estimatedWaitSeconds: 0,
  paused: false,
  ...patch,
});

describe('placeEstimate', () => {
  test('a faster browser is recommended, scaled by the job history and the WASM factor', () => {
    const estimate = placeEstimate(server({ estimatedWaitSeconds: 180 }), 0.8, 'precise');
    const mid = (65 * 0.8 * WASM_JOB_FACTOR) / 1.7;
    expect(estimate.local!.from).toBeCloseTo(mid * 0.85);
    expect(estimate.local!.to).toBeCloseTo(mid * 1.15);
    expect(estimate.recommended).toBe('local');
    expect(estimate.close).toBe(false);
  });
  test('a slow browser leaves the server recommended', () => {
    expect(placeEstimate(server(), 6.8, 'precise').recommended).toBe('server');
  });
  test('within 20 % it is a tie and the server stays the default', () => {
    const estimate = placeEstimate(server(), 1.7 / WASM_JOB_FACTOR, 'precise');
    expect(estimate.close).toBe(true);
    expect(estimate.recommended).toBe('server');
  });
  test('without job history the server time comes from its workload', () => {
    const estimate = placeEstimate(server({ medianJobSeconds: null }), null, 'fast');
    expect(estimate.serverCompute).toBeCloseTo(1.7 * JOB_PER_BENCHMARK.fast);
    expect(estimate.local).toBeNull();
    // Сравнивать не с чем: метки «быстрее» нет ни у кого.
    expect(estimate.compared).toBe(false);
  });
  test('a paused server sends the job to the browser', () => {
    expect(placeEstimate(server({ paused: true }), 6.8, 'precise').recommended).toBe('local');
  });
});

describe('localPackArgs', () => {
  test('the same flags the server passes for the same form', () => {
    const form = new FormData();
    form.append('clearance', '0.7');
    form.append('nozzleClean', 'off');
    form.append('layout', 'grid');
    form.append('precision', 'fast');
    form.append('edgeMargin', '4');
    form.append('supportOverlapMm', '0.5');
    expect(localPackArgs(form)).toEqual([
      'colored_3mf_packer',
      '--source',
      LOCAL_PATHS.input,
      '--profile',
      LOCAL_PATHS.profile,
      '--output',
      LOCAL_PATHS.output,
      '--work-dir',
      LOCAL_PATHS.workDir,
      '--clearance',
      '0.7',
      '--attempts',
      '16000',
      '--support-source',
      'model',
      '--edge-margin',
      '4',
      '--layout',
      'grid',
      '--precision',
      'fast',
      '--support-overlap-mm',
      '0.5',
      '--cache-dir',
      LOCAL_PATHS.cacheDir,
    ]);
  });
  test('defaults the CLI already has are not passed', () => {
    const form = new FormData();
    form.append('clearance', '0.7');
    form.append('precision', 'precise');
    form.append('nozzleClean', 'OFF');
    const args = localPackArgs(form);
    expect(args).not.toContain('--precision');
    expect(args).not.toContain('--nozzle-clean');
  });
});

describe('printer detection in the browser', () => {
  const profiles = [
    { id: 'p1s', name: 'Bambu Lab P1S' },
    { id: 'u1', name: 'Snapmaker U1' },
  ] as PrinterProfile[];
  test('exact name, or the name with a variant after a space, and only when unambiguous', () => {
    expect(matchProfile('bambu lab p1s', profiles)).toBe('p1s');
    expect(matchProfile('Snapmaker U1 (0.4 nozzle)', profiles)).toBe('u1');
    expect(matchProfile('Bambu Lab P1', profiles)).toBeNull();
  });
  test('bed from settings like OrcaBed: rectangle, height, exclusion bounding box', () => {
    expect(
      projectBed({
        printable_area: ['0x0', '256x0', '256x256', '0x256'],
        printable_height: '250',
        bed_exclude_area: ['0x0', '18x0', '18x28', '0x28'],
      })
    ).toEqual({ printableArea: [0, 0, 256, 256], exclusionRectangles: [[0, 0, 18, 28]], printableHeight: 250 });
    expect(projectBed({ printable_area: '0x0,10x0,5x8' })).toBeNull();
    expect(bedExclusions(['0x0'])).toEqual([]);
  });
  test('a 3MF is read without leaving the browser', async () => {
    const settings = { printer_model: 'Bambu Lab P1S', printable_area: ['0x0', '256x0', '256x256', '0x256'] };
    const archive = zipSync({ 'Metadata/project_settings.config': strToU8(JSON.stringify(settings)) });
    const file = new File([archive], 'koza.3mf');
    expect(await detectInBrowser(file, profiles)).toEqual({
      profileId: 'p1s',
      printerModel: 'Bambu Lab P1S',
      kind: '3mf',
      projectBed: null,
    });
  });
});

describe('LocalProgress', () => {
  test('stage events give the server-shaped stage, label, history and a monotonic percent', () => {
    let now = 0;
    const progress = new LocalProgress(() => now);
    progress.onLine('{"event":"plan","stages":["modelling","packing","assembling","writing"]}');
    progress.onLine('{"event":"stage","stage":"modelling","detail":{"rotation_deg":180}}');
    now = 10_000;
    progress.onLine('{"event":"stage","stage":"packing","detail":{"step":0,"steps":2,"resolution_mm":0.25}}');
    const stage = progress.jobStage()!;
    expect(stage.id).toBe('packing');
    expect(stage.planned).toEqual(['modelling', 'packing', 'assembling', 'writing']);
    expect(stage.history!.map((span) => [span.id, span.endedAtMs])).toEqual([
      ['modelling', 10_000],
      ['packing', null],
    ]);
    expect(stage.history![0].note).toBe('повороты 180°');
    expect(progress.message()).toBe('Раскладка объектов · сетка 0,25 мм');
    const before = progress.percent;
    now = 20_000;
    progress.tick();
    expect(progress.percent).toBeGreaterThanOrEqual(before);
    expect(progress.percent).toBeGreaterThanOrEqual(15);
  });
});

test('benchmark seconds are read from the packer event line only', () => {
  expect(benchmarkSeconds('pack_footprint: 6/6\n{"event":"benchmark","seconds":1.685,"threads":2}\n')).toBe(1.685);
  expect(benchmarkSeconds('{"event":"stage"}\n')).toBeNull();
});

test('packInfo reads the report like JobReportParser.parsePack', () => {
  const report = strToU8(
    JSON.stringify({
      object_count: 43,
      precision: 'precise',
      target_slicer: 'Bambu Studio 02.09.01.70',
      tower: { anchor: { x: 220, y: 210 }, size: [20, 11.2] },
    })
  );
  expect(packInfo(report, 'p1s', 0.7)).toEqual({
    objectCount: 43,
    profileId: 'p1s',
    clearanceMm: 0.7,
    time: null,
    supportsDetected: null,
    supportOverlapMm: null,
    tower: { anchorXMm: 220, anchorYMm: 210, widthMm: 20, depthMm: 11.2 },
    targetSlicer: 'Bambu Studio 02.09.01.70',
    precision: 'precise',
  });
  expect(packInfo(strToU8('{}'), 'p1s', 0.7)).toBeNull();
});

test('browser windows use the strict model and preserve the time report', () => {
  const form = new FormData();
  for (const [k,v] of Object.entries({timeWindowHours:'12',timeMarginPct:'8',amsCorrection:'true',changeSeconds:'92'})) form.set(k,v);
  const args=localPackArgs(form);
  for (const [flag,value] of [['--time-window-hours','12'],['--time-margin-pct','8'],['--change-seconds','92'],['--support-source','model']]) expect(args[args.indexOf(flag)+1]).toBe(value);
  expect(args).toContain('--ams-correction'); expect(args).not.toContain('--verify');
  const report={object_count:4,time:{source:'model',window_hours:12,margin_pct:8,real_change_s:92,chosen_count:4,corrected_s:40600,samples:[{count:1},{count:4},{count:8}]}};
  expect(packInfo(strToU8(JSON.stringify(report)), 'test', 0.7)?.time).toMatchObject({source:'model',chosenCount:4,fullCount:8,correctedSeconds:40600});
});
