import { describe, expect, test } from 'bun:test';
import { strToU8, zipSync } from 'fflate';
import type { PrinterProfile } from '../src/api/types';
import { benchmarkSeconds } from '../src/compute/benchmark';
import { JOB_PER_BENCHMARK, WASM_JOB_FACTOR, type ServerCompute, placeEstimate } from '../src/compute/estimate';
import { localParamsView, packInfo } from '../src/compute/localJobs';
import { LocalProgress } from '../src/compute/localProgress';
import { LOCAL_PATHS, localPackArgs } from '../src/compute/packArgs';
import { DEFAULT_PACK_FORM, newLocalFile, packFormData, packRequestParts, valuesFromParams } from '../src/pages/pack/packFormValues';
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
    form.append('autoOrient', 'true');
    expect(localParamsView(form).autoOrient).toBe(true);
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
      'offline',
      '--edge-margin',
      '4',
      '--layout',
      'grid',
      '--orientation',
      'auto',
      '--precision',
      'fast',
      '--support-overlap-mm',
      '0.5',
      '--cache-dir',
      LOCAL_PATHS.cacheDir,
    ]);
  });
  test('orientation choice survives submission and repacking an opened job', () => {
    const values = { ...DEFAULT_PACK_FORM, autoOrient: true };
    const parts = packRequestParts(values, {
      nozzleCleanAvailable: false,
      ams: { on: false, seconds: '', available: false },
    });
    const form = (autoOrient: boolean) =>
      packFormData(
        new File(['mesh'], 'part.3mf'),
        { ...values, autoOrient },
        { kind: 'profile', profileId: 'test_bed' },
        parts
      );
    const manual = packFormData(
      new File(['mesh'], 'part.3mf'),
      { ...values, autoOrient: false, orientationDeg: '30', supportMethod: 'probe' },
      { kind: 'profile', profileId: 'test_bed' },
      parts
    );
    expect(manual.get('supportMethod')).toBe('probe');
    const manualArgs = localPackArgs(manual);
    expect(manualArgs[manualArgs.indexOf('--orientation') + 1]).toBe('30');
    expect(manualArgs[manualArgs.indexOf('--support-source') + 1]).toBe('offline');
    expect(valuesFromParams(localParamsView(manual), DEFAULT_PACK_FORM).orientationDeg).toBe('30');
    expect(form(false).has('autoOrient')).toBe(false);
    expect(form(true).get('autoOrient')).toBe('true');
    const params = localParamsView(form(true));
    expect(valuesFromParams(params, DEFAULT_PACK_FORM).autoOrient).toBe(true);
    expect(valuesFromParams({ ...params, autoOrient: undefined }, values).autoOrient).toBe(false);
  });
  test('defaults the CLI already has are not passed', () => {
    const form = new FormData();
    form.append('clearance', '0.7');
    form.append('precision', 'precise');
    form.append('nozzleClean', 'OFF');
    const args = localPackArgs(form);
    expect(args).not.toContain('--precision');
    expect(args).not.toContain('--nozzle-clean');
    expect(args).not.toContain('--orientation');
    expect(localParamsView(form).autoOrient).toBe(false);
  });

  test('an extra pair is relative to the manual turn and survives repacking', () => {
    const values = { ...DEFAULT_PACK_FORM, orientationDeg: '35', extraRotationDeg: '60' };
    const parts = packRequestParts(values, { nozzleCleanAvailable: true, ams: { available: false, on: false, seconds: '' } });
    const form = packFormData(new File([''], 'model.3mf'), values, { kind: 'profile', profileId: 'p' }, parts);
    const arg = (value: string) => {
      form.set('extraRotationDeg', value);
      const args = localPackArgs(form);
      return args[args.indexOf('--rotations') + 1];
    };
    expect(form.get('extraRotationDeg')).toBe('60');
    expect(valuesFromParams(localParamsView(form), DEFAULT_PACK_FORM).extraRotationDeg).toBe('60');
    expect(arg('60')).toBe('0,180,60,240');
    expect(arg('-60')).toBe('0,180,300,120');
    expect(arg('90')).toBe('0,180,90,270');
    expect(localPackArgs(form, true)).not.toContain('--rotations');
    form.set('autoOrient', 'true');
    expect(localPackArgs(form)).not.toContain('--rotations');
    form.delete('autoOrient');
    form.set('extraRotationDeg', '180');
    expect(localPackArgs(form)).not.toContain('--rotations');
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
  test('browser-only alternate names require an exact catalog model and matching bed', async () => {
    const profiles = [{ id: 'example', name: 'Qidi X-Plus 5', printableArea: [0, 0, 100, 100] }] as PrinterProfile[];
    const file = (model: string, width: number) => new File([zipSync({
      'Metadata/project_settings.config': strToU8(JSON.stringify({
        printer_model: model, printable_area: ['0x0', width + 'x0', width + 'x100', '0x100', '0x0'],
      })),
    })], 'example.3mf');
    expect((await detectInBrowser(file('X-Plus 5', 100), profiles, true)).alias).toBe('X-Plus 5');
    expect((await detectInBrowser(file('X-Plus 5', 101), profiles, true)).profileId).toBeNull();
    expect((await detectInBrowser(file('X-Plus 5', 100), profiles)).profileId).toBeNull();
    expect((await detectInBrowser(file('X-Plus 5 Pro', 100), profiles, true)).profileId).toBeNull();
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
    expect(projectBed({ printable_area: '0x0,10x0,5x8,0x0' })).toBeNull();
    expect(projectBed({ printable_area: '0x0,10x0,10x8,0x8,0x0' })?.printableArea).toEqual([0, 0, 10, 8]);
    expect(bedExclusions(['0x0'])).toEqual([]);
  });
  test('an ordinary Hybrid upload, including object overrides, needs the native probe worker', async () => {
    const needsServer = async (enable: unknown, style: unknown, overrides = '') => {
      const entries = {
        'Metadata/project_settings.config': strToU8(JSON.stringify({ enable_support: enable, support_style: style })),
        'Metadata/model_settings.config': strToU8(overrides),
      };
      return (await detectInBrowser(new File([zipSync(entries)], 'new.3mf'), profiles)).needsSupportProbes === true;
    };
    expect(await needsServer(['1'], 'tree_hybrid')).toBe(true);
    expect(await needsServer(false, 'tree_hybrid')).toBe(false);
    expect(await needsServer(true, 'tree_organic')).toBe(false);
    expect(await needsServer(false, 'default', '<object id="7"><metadata key="support_style" value="tree_hybrid"/><metadata key="enable_support" value="1"/></object>')).toBe(true);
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
      orientation: { turn_deg: 15 },
      precision: 'precise',
      target_slicer: 'Bambu Studio 02.09.01.70',
      tower: { anchor: { x: 220, y: 210 }, size: [20, 11.2] },
    })
  );
  expect(packInfo(report, 'p1s', 0.7)).toEqual({
    objectCount: 43,
    orientationDeg: 15,
    profileId: 'p1s',
    clearanceMm: 0.7,
    time: null,
    supportsDetected: null,
    supportOverlapMm: null,
    tower: { anchorXMm: 220, anchorYMm: 210, widthMm: 20, depthMm: 11.2 },
    targetSlicer: 'Bambu Studio 02.09.01.70',
    precision: 'precise',
  });
  const hybrid = { object_count: 3, probes: [{ model: 'tree_hybrid_envelope', runs: 0 }] };
  expect(packInfo(strToU8(JSON.stringify(hybrid)), 'test', 0.7)?.supportModel).toBe('tree_hybrid_envelope');
  expect(packInfo(strToU8('{}'), 'p1s', 0.7)).toBeNull();
});

test('automatic tower width is a result, not an instruction to pin the next job', () => {
  const previous = { ...DEFAULT_PACK_FORM, towerWidth: '17', orientationDeg: '20', extraRotationDeg: '60' };
  expect(newLocalFile(previous, 'fresh.3MF')).toMatchObject({
    autoOrient: true,
    towerWidth: '',
    orientationDeg: '',
    extraRotationDeg: '',
    clearance: '0.7',
  });
  expect(newLocalFile(previous, 'part.stl').autoOrient).toBe(false);
  expect(previous.towerWidth).toBe('17');
  const form = new FormData();
  form.set('clearance', '0.7');
  form.set('layout', 'dense');
  form.set('autoOrient', 'true');
  const args = localPackArgs(form);
  expect(args).not.toContain('--tower-width');
  expect(args).not.toContain('--probe-library');
  expect(args[args.indexOf('--support-source') + 1]).toBe('offline');
  const report = { object_count: 7, auto_tower_width_mm: 17, support_source: 'model', probes: [{ model: 'organic_angle_refit' }] };
  expect(packInfo(strToU8(JSON.stringify(report)), 'test', 0.7)).toMatchObject({
    autoTowerWidthMm: 17,
    supportSource: 'model',
    supportModel: 'organic_angle_refit',
  });
  expect(localParamsView(form).towerWidth).toBeNull();
  form.set('towerWidth', '20');
  expect(localPackArgs(form)).toContain('--tower-width');
});

test('browser windows use the strict model and preserve the time report', () => {
  const form = new FormData();
  for (const [k,v] of Object.entries({timeWindowHours:'12',timeMarginPct:'8',amsCorrection:'true',changeSeconds:'92'})) form.set(k,v);
  const args=localPackArgs(form);
  for (const [flag,value] of [['--time-window-hours','12'],['--time-margin-pct','8'],['--change-seconds','92'],['--support-source','offline']]) expect(args[args.indexOf(flag)+1]).toBe(value);
  expect(args).toContain('--ams-correction'); expect(args).not.toContain('--verify');
  const report={object_count:4,time:{source:'model',window_hours:12,margin_pct:8,real_change_s:92,chosen_count:4,corrected_s:40600,samples:[{count:1},{count:4},{count:8}]}};
  expect(packInfo(strToU8(JSON.stringify(report)), 'test', 0.7)?.time).toMatchObject({source:'model',chosenCount:4,fullCount:8,correctedSeconds:40600});
});
