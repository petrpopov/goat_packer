import { computeAsset } from './asset';
import type { ScheduleInfo } from '@/api/types';
import { tr } from '@/i18n';
import { LOCAL_PATHS } from './packArgs';
import { runWasi, type WasiRun } from './wasi/runWasi';

export const schedulePaths = {
  csv: '/out/schedule.csv',
  report: '/out/report.json',
  plates: '/out/plates.3mf',
};

export function scheduleArgs(form: FormData) {
  function field(key: string, pattern: RegExp) {
    const value = form.get(key);
    if (typeof value !== 'string' || !pattern.test(value)) throw new Error(tr('Проверьте параметры расписания'));
    return value;
  }
  const clock = /^\d{1,2}:\d{2}$/;
  const minutes = /^\d+$/;
  const ams = form.get('amsCorrection') === 'true';
  const printer = [
    'profile=' + LOCAL_PATHS.profile,
    'source=' + LOCAL_PATHS.input,
    'plates-3mf=' + schedulePaths.plates,
    'prep-min=' + field('prepMin', minutes),
  ];
  if (ams && form.get('changeSeconds')) printer.push('change-s=' + field('changeSeconds', /^\d+(?:\.\d+)?$/));
  return [
    'daily_scheduler',
    '--printer',
    printer.join(','),
    '--bench-mode',
    'model',
    '--day-start',
    field('dayStart', clock),
    '--night-start',
    field('nightStart', clock),
    '--horizon-end',
    field('horizonEnd', clock),
    '--turnaround-min',
    field('turnaroundMin', minutes),
    '--output-schedule',
    schedulePaths.csv,
    '--output-report',
    schedulePaths.report,
    ...(ams ? ['--ams-correction'] : []),
  ];
}

function time(seconds: number) {
  const day = Math.floor(seconds / 86400);
  const hh = Math.floor(seconds / 3600) % 24;
  const mm = Math.floor(seconds / 60) % 60;
  return (day ? 'D+' + day + ' ' : '') + String(hh).padStart(2, '0') + ':' + String(mm).padStart(2, '0');
}

interface Batch {
  sequence: number;
  batch_size: number;
  start_seconds: number;
  end_seconds: number;
  slicer_seconds: number;
  preparation_seconds: number;
  filament_grams: number;
  cumulative_objects: number;
  overnight: boolean;
}
interface Plan {
  printer: string;
  total_objects: number;
  total_filament_grams: number;
  completion_seconds: number;
  jobs: Batch[];
}

/** The CLI report is the source of truth. Only adapt names and clock labels for ScheduleSummary. */
export function scheduleInfo(bytes: Uint8Array): ScheduleInfo {
  const plan: Plan = JSON.parse(new TextDecoder().decode(bytes)).printers[0].variable_batch_schedule;
  const sizes = new Set<number>();
  const plates: ScheduleInfo['plates'] = [];
  const jobs = plan.jobs.map((j) => {
    const startClock = time(j.start_seconds);
    if (!sizes.has(j.batch_size)) {
      sizes.add(j.batch_size);
      plates.push({ label: j.batch_size + ' pcs @ ' + startClock, objectCount: j.batch_size });
    }
    return {
      sequence: j.sequence,
      batchSize: j.batch_size,
      startClock,
      endClock: time(j.end_seconds),
      startSeconds: j.start_seconds,
      endSeconds: j.end_seconds,
      slicerSeconds: j.slicer_seconds,
      preparationSeconds: j.preparation_seconds,
      filamentGrams: j.filament_grams,
      cumulativeObjects: j.cumulative_objects,
      overnight: j.overnight,
    };
  });
  return {
    source: 'model',
    printer: plan.printer,
    totalObjects: plan.total_objects,
    totalFilamentGrams: plan.total_filament_grams,
    completionClock: time(plan.completion_seconds),
    jobs,
    plates,
  };
}

// Load the planning binary only on demand. No SharedArrayBuffer or slicer is required.
let compiled: Promise<WebAssembly.Module> | undefined;
export async function runSchedule(form: FormData, input: Pick<WasiRun, 'files' | 'onOutput' | 'signal'>) {
  compiled ??= WebAssembly.compileStreaming(fetch(computeAsset('/free/schedule.wasm'))).catch((error: unknown) => {
    compiled = undefined;
    throw error;
  });
  return runWasi(
    {
      ...input,
      module: await compiled,
      args: scheduleArgs(form),
      dirs: ['/job', '/out'],
      collect: ['/out/'],
      env: { RAYON_NUM_THREADS: '1', GOAT_LOG_FORMAT: 'json' },
      threads: 1,
    },
    true
  );
}
