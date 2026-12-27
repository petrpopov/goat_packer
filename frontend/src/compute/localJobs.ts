import { isMeasurementKey } from './measurements';
import type { Execution } from './threads';
import { tr } from '@/i18n';
/**
 * Задачи упаковки, посчитанные в этом браузере. Идущая задача живёт в памяти вкладки (её прогресс
 * строится из событий пакера), законченная — в IndexedDB. Статус отдаётся в форме ответа сервера
 * (JobStatusResponse), поэтому страница задачи не различает, где она считалась.
 */
import type {
  JobArtifact,
  JobStatusResponse,
  PackJobInfo,
  PackParamsView,
  PackPrecision,
  PackTowerInfo,
  PrinterProfile,
} from '../api/types';
import { randomId } from '../utils/randomId';
import { LocalProgress } from './localProgress';
import { type LocalJobRecord, loadLocalJob, loadPackerCache, saveLocalJob, savePackerCache } from './localStore';
import { LOCAL_PATHS, localPackArgs } from './packArgs';
import { stlTemplate } from './stlTemplate';
import { isStlName } from '../utils/printers';
import { runSchedule, scheduleInfo, schedulePaths } from './schedule';
import { runPacker } from './packer';
import { WasiAborted } from './wasi/runWasi';

export const LOCAL_JOB_PREFIX = 'local-';
export const isLocalJobId = (jobId: string | null): jobId is string => jobId?.startsWith(LOCAL_JOB_PREFIX) ?? false;

/** Ссылка на файл локальной задачи: скачивается из IndexedDB, не с сервера. */
const LOCAL_URL_PREFIX = 'local:';
export const isLocalDownload = (url: string) => url.startsWith(LOCAL_URL_PREFIX);

const OUTPUT_NAMES = { plate: 'packed.3mf', report: 'packed.verification.json', log: 'log.txt' } as const;
const MIME_3MF = 'model/3mf';

interface LiveJob {
  activeWorkers?:number;
  record: LocalJobRecord;
  progress: LocalProgress;
  log: string[];
  abort: AbortController;
}

const live = new Map<string, LiveJob>();

export interface LocalPackRequest {
  execution: Execution;
  file: File;
  form: FormData;
  profile: PrinterProfile;
  params: PackParamsView;
  /** JSON профиля для `--profile` (как у задачи на сервере). */
  packerProfile: Uint8Array;
}

/** Строки вывода приходят кусками: целые строки — в трекер и журнал. */
function lineSplitter(onLine: (line: string) => void) {
  let pending = '';
  return {
    push(text: string) {
      const lines = (pending + text).split('\n');
      pending = lines.pop() ?? '';
      lines.forEach(onLine);
    },
    flush() {
      if (pending) onLine(pending);
      pending = '';
    },
  };
}

function towerOf(report: Record<string, unknown>): PackTowerInfo | null {
  const tower = report.tower as { anchor?: { x?: number; y?: number }; size?: number[] } | undefined;
  if (typeof tower?.anchor?.x !== 'number' || typeof tower.anchor.y !== 'number') return null;
  const size = tower.size?.length === 2 ? tower.size : null;
  return {
    anchorXMm: tower.anchor.x,
    anchorYMm: tower.anchor.y,
    widthMm: size?.[0] ?? null,
    depthMm: size?.[1] ?? null,
  };
}

/** Итог по отчёту пакера — как JobReportParser.parsePack на сервере; null — отчёта нет. */
export function packInfo(
  reportBytes: Uint8Array | undefined,
  profileId: string,
  clearanceMm: number
): PackJobInfo | null {
  if (!reportBytes) return null;
  const report = JSON.parse(new TextDecoder().decode(reportBytes)) as Record<string, unknown>;
  if (typeof report.object_count !== 'number' || report.object_count < 0) return null;
  const supportModel = Array.isArray(report.probes)
    ? report.probes.find((probe) => typeof probe?.model === 'string')?.model
    : null;
  const timing = report.time as {
    source: 'model';
    window_hours: number;
    margin_pct: number;
    real_change_s: number | null;
    samples: { count: number }[];
    chosen_count: number;
    corrected_s: number;
  } | null;
  return {
    objectCount: report.object_count,
    profileId,
    clearanceMm,
    time: timing
      ? {
          source: timing.source,
          windowHours: timing.window_hours,
          marginPct: timing.margin_pct,
          realChangeSeconds: timing.real_change_s,
          chosenCount: timing.chosen_count,
          correctedSeconds: timing.corrected_s,
          fullCount: timing.samples.reduce((n, sample) => Math.max(n, sample.count), timing.chosen_count),
        }
      : null,
    supportsDetected: typeof report.supports_detected === 'boolean' ? report.supports_detected : null,
    ...(typeof report.support_source === 'string' ? { supportSource: report.support_source } : {}),
    ...(supportModel ? { supportModel } : {}),
    ...(typeof report.auto_tower_width_mm === 'number' ? { autoTowerWidthMm: report.auto_tower_width_mm } : {}),
    supportOverlapMm: typeof report.support_overlap_mm === 'number' ? report.support_overlap_mm : null,
    tower: towerOf(report),
    targetSlicer: typeof report.target_slicer === 'string' && report.target_slicer ? report.target_slicer : null,
    orientationDeg:
      typeof report.orientation === 'object' &&
      report.orientation &&
      'turn_deg' in report.orientation &&
      typeof report.orientation.turn_deg === 'number'
        ? report.orientation.turn_deg
        : null,
    precision: typeof report.precision === 'string' ? (report.precision as PackPrecision) : null,
  };
}

/** Последняя строка `error: …` пакера — причина отказа для пользователя. */
function failureReason(log: string[]): string {
  const line = [...log].reverse().find((entry) => entry.startsWith('error:'));
  return line ? line.slice('error:'.length).trim() : tr('Расчёт в браузере не удался');
}

const numberOrNull = (form: FormData, name: string) => {
  const value = form.get(name);
  return typeof value === 'string' && value.trim() !== '' ? Number(value) : null;
};

/** Параметры задачи для её карточки — из тех же полей формы, что ушли бы на сервер. */
export function localParamsView(form: FormData): PackParamsView {
  const text = (name: string) => (typeof form.get(name) === 'string' ? (form.get(name) as string) : '');
  return {
    clearance: numberOrNull(form, 'clearance') ?? 0,
    layout: text('layout') === 'grid' ? 'grid' : 'dense',
    precision: text('precision') === 'fast' ? 'fast' : 'precise',
    autoOrient: text('autoOrient') === 'true',
    orientationDeg: numberOrNull(form, 'orientationDeg'),
    extraRotationDeg: numberOrNull(form, 'extraRotationDeg'),
    nozzleClean: text('nozzleClean').toLowerCase() === 'off' ? '' : text('nozzleClean'),
    edgeMargin: numberOrNull(form, 'edgeMargin'),
    towerWidth: numberOrNull(form, 'towerWidth'),
    timeWindowHours: numberOrNull(form, 'timeWindowHours'),
    timeMarginPct: numberOrNull(form, 'timeMarginPct'),
    amsCorrection: text('amsCorrection') === 'true',
    changeSeconds: numberOrNull(form, 'changeSeconds'),
    supportOverlapMm: numberOrNull(form, 'supportOverlapMm'),
    customBed: null,
    slicer: text('slicer') || null,
  };
}

type LocalScheduleRequest = Omit<LocalPackRequest, 'params' | 'execution'> & { params: null };
type Request = LocalPackRequest | LocalScheduleRequest;

export async function scheduleSource(form: FormData, profile: PrinterProfile): Promise<File> {
  const id = form.get('packJobId');
  if (typeof id === 'string' && isLocalJobId(id)) {
    const record = live.get(id)?.record ?? (await loadLocalJob(id));
    const plate = record?.outputs[OUTPUT_NAMES.plate];
    if (record?.status === 'SUCCEEDED' && record.profile?.id === profile.id && plate)
      return new File([plate], record.originalName.replace(/\.(3mf|stl)$/i, '') + '-packed.3mf', { type: MIME_3MF });
  } else if (id === null && form.get('file') instanceof File) return form.get('file') as File;
  throw new Error(tr('Готовый стол не найден. Выберите файл 3MF.'));
}

export function startLocalPack(request: LocalPackRequest) {
  return startJob(request);
}
export function startLocalSchedule(request: LocalScheduleRequest) {
  return startJob(request);
}
function startJob(request: Request): string {
  const jobId = LOCAL_JOB_PREFIX + randomId();
  const record: LocalJobRecord = {
    jobId,
    kind: request.params === null ? 'schedule' : 'pack',
    execution:request.params===null ? undefined : request.execution,
    originalName: request.file.name,
    createdAt: new Date().toISOString(),
    finishedAt: null,
    status: 'RUNNING',
    error: null,
    profile: request.profile,
    params: request.params,
    pack: null,
    layout: null,
    stage: null,
    input: request.file,
    outputs: {},
    seconds: null,
  };
  const job: LiveJob = { record, progress: new LocalProgress(), log: [], abort: new AbortController() };
  live.set(jobId, job);
  void runJob(job, request);
  return jobId;
}

async function runJob(job: LiveJob, request: Request) {
  const { record, progress, log } = job;
  const lines = lineSplitter((line) => {
    log.push(line);
    progress.onLine(line);
  });
  try {
    await saveLocalJob(record);
    const stl = request.params !== null && isStlName(request.file.name);
    const files: Record<string, Uint8Array> = {
      [stl ? LOCAL_PATHS.stl : LOCAL_PATHS.input]: new Uint8Array(await request.file.arrayBuffer()),
      [LOCAL_PATHS.profile]: request.packerProfile,
    };
    if (stl)
      files[LOCAL_PATHS.template] = stlTemplate(
        request.profile,
        JSON.parse(new TextDecoder().decode(request.packerProfile))
      );
    const callbacks = {
      onOutput: (_fd: 1 | 2, text: string) => lines.push(text),
      signal: job.abort.signal,
    };
    if (request.params === null) {
      const result = await runSchedule(request.form, { files, ...callbacks });
      lines.flush();
      if (result.code !== 0) throw new Error(failureReason(log));
      const output = (path: string) => {
        const bytes = result.files[path];
        if (!bytes?.length) throw new Error(tr('Не удалось создать файлы расписания'));
        return bytes as Uint8Array<ArrayBuffer>;
      };
      record.schedule = scheduleInfo(output(schedulePaths.report));
      record.outputs['plates.3mf'] = new Blob([output(schedulePaths.plates)], { type: MIME_3MF });
      record.outputs['schedule.csv'] = new Blob([output(schedulePaths.csv)], { type: 'text/csv' });
      record.outputs['report.json'] = new Blob([output(schedulePaths.report)], { type: 'application/json' });
      record.seconds = result.seconds;
      record.status = 'SUCCEEDED';
    } else {
      const cache = await loadPackerCache(LOCAL_PATHS.cacheDir);
      const measured = Object.keys(cache).some((path) =>
        isMeasurementKey(path.slice(LOCAL_PATHS.cacheDir.length + 1))
      );
      const result = await runPacker({
        args: localPackArgs(request.form, stl, measured),
        execution: request.execution,
        onActive: (n)=>{job.activeWorkers=n;},
        files: { ...cache, ...files },
        dirs: [LOCAL_PATHS.workDir, LOCAL_PATHS.cacheDir],
        collect: [LOCAL_PATHS.output, LOCAL_PATHS.report, `${LOCAL_PATHS.cacheDir}/`],
        ...callbacks,
      });
      lines.flush();
      const report = result.files[LOCAL_PATHS.report];
      const pack = result.code === 0 ? packInfo(report, request.profile.id, request.params.clearance) : null;
      // A poll stops permanently at the first terminal status. Finish
      // asynchronous cache work before publishing the plate, scene,
      // stage history and log together in the same event-loop turn.
      if (pack) {
        try {
          await savePackerCache(LOCAL_PATHS.cacheDir, result.files, new Set(Object.keys(cache)));
        } catch {
          log.push('Could not persist packer cache');
        }
        if (job.abort.signal.aborted) throw new WasiAborted();
      }
      record.status = pack ? 'SUCCEEDED' : 'FAILED';
      record.error = pack ? null : (result.traps[0] ?? failureReason(log));
      record.seconds = result.seconds;
      record.pack = pack;
      // Файлы ядра — копии в обычных ArrayBuffer (slice), не представления общей памяти.
      const plate = result.files[LOCAL_PATHS.output] as Uint8Array<ArrayBuffer> | undefined;
      if (plate) record.outputs[OUTPUT_NAMES.plate] = new Blob([plate], { type: MIME_3MF });
      if (report)
        record.outputs[OUTPUT_NAMES.report] = new Blob([report as Uint8Array<ArrayBuffer>], {
          type: 'application/json',
        });
    }
  } catch (error) {
    lines.flush();
    record.status = error instanceof WasiAborted ? 'CANCELLED' : 'FAILED';
    record.error = error instanceof Error ? error.message : String(error);
  }
  progress.finish();
  record.finishedAt = new Date().toISOString();
  record.layout = progress.layout;
  record.stage = progress.jobStage();
  record.outputs[OUTPUT_NAMES.log] = new Blob([log.join('\n')], { type: 'text/plain' });
  try {
    await saveLocalJob(record);
    live.delete(record.jobId);
  } catch {
    // Keep the result available for downloading in this tab when IndexedDB is full.
    log.push('Could not persist job');
  }
}

export function cancelLocalJob(jobId: string): boolean {
  const job = live.get(jobId);
  if (!job || job.record.status !== 'RUNNING') return false;
  job.abort.abort();
  return true;
}

function artifacts(record: LocalJobRecord): JobArtifact[] {
  return Object.entries(record.outputs).map(([name, blob]) => ({
    name,
    sizeBytes: blob.size,
    downloadUrl: `${LOCAL_URL_PREFIX}${record.jobId}/${name}`,
  }));
}

function statusOf(record: LocalJobRecord, job: LiveJob | undefined): JobStatusResponse {
  job?.progress.tick();
  const running = record.status === 'RUNNING';
  return {
    jobId: record.jobId,
    kind: record.kind ?? 'pack',
    execution:record.execution,
    activeWorkers: running ? job?.activeWorkers : undefined,
    canManage: true,
    originalName: record.originalName,
    status: record.status,
    phase: null,
    progressPercent: running ? (job?.progress.percent ?? 0) : 100,
    phaseMessage: running ? (job?.progress.message() ?? null) : null,
    error: record.error,
    createdAt: record.createdAt,
    finishedAt: record.finishedAt,
    artifacts: running ? [] : artifacts(record),
    pack: record.pack,
    profile: record.profile,
    params: record.params,
    schedule: record.schedule ?? null,
    stage: running ? (job?.progress.jobStage() ?? null) : record.stage,
    layout: running ? (job?.progress.layout ?? null) : record.layout,
  };
}

export async function localJobStatus(jobId: string): Promise<JobStatusResponse | null> {
  const job = live.get(jobId);
  if (job) return statusOf(job.record, job);
  const record = await loadLocalJob(jobId);
  // Вкладку закрыли посреди расчёта: запись осталась «идущей», но считать её некому.
  if (record?.status === 'RUNNING') {
    record.status = 'FAILED';
    record.error = tr('Расчёт прервался: вкладку закрыли или перезагрузили до конца');
    await saveLocalJob(record);
  }
  return record ? statusOf(record, undefined) : null;
}

/** Файл локальной задачи по ссылке `local:<jobId>/<name>`. */
export async function localDownload(url: string): Promise<{ blob: Blob; name: string } | null> {
  const [jobId, name] = url.slice(LOCAL_URL_PREFIX.length).split('/');
  const blob = (live.get(jobId)?.record ?? (await loadLocalJob(jobId)))?.outputs[name];
  return blob ? { blob, name } : null;
}

/** Вход локальной задачи (сцена и «Упаковать заново»). */
export async function localJobInput(jobId: string): Promise<File | null> {
  const record = live.get(jobId)?.record ?? (await loadLocalJob(jobId));
  return record ? new File([record.input], record.originalName) : null;
}
