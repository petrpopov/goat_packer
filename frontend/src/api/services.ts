import { computeAsset } from '../compute/asset';
import { cancelServerJob, enqueueJob, uploadFile, type Submission } from './submission';
import { tr } from '@/i18n';
import {
  cancelLocalJob,
  startLocalSchedule, scheduleSource,
  isLocalDownload,
  isLocalJobId,
  localDownload,
  localJobInput,
  localJobStatus,
} from '../compute/localJobs';
import { deleteLocalJob } from '../compute/localStore';
import type { ServerCompute } from '../compute/estimate';
import { isStlName } from '../utils/printers';
import { detectInBrowser, vendorName } from '../utils/projectDetection';
import { randomId } from '../utils/randomId';
import { ApiError, api, serverApi, serverMode, standalone, type UploadProgress } from './http';
import type {
  DetectProfileResponse,
  JobArtifact,
  JobStatusResponse,
  PackPrecision,
  PrinterProfile,
  StartJobResponse,
} from './types';

interface StaticCatalog {
  profiles: PrinterProfile[];
  packer: Record<string, unknown>;
}
let bundle: Promise<StaticCatalog> | undefined;
function freeCatalog() {
  bundle ??= fetch(computeAsset('/free/catalog.json')).then(async (response): Promise<StaticCatalog> => {
    if (!response.ok) throw new Error(tr('Не удалось загрузить профили'));
    return response.json();
  }).catch((error: unknown) => {
    bundle = undefined;
    throw error;
  });
  return bundle;
}
export async function fetchProfiles(): Promise<PrinterProfile[]> {
  if (standalone) return (await freeCatalog()).profiles;
  return serverMode ? serverApi.get<PrinterProfile[]>('/profiles') : api.get<PrinterProfile[]>('/profiles');
}

/**
 * Автоопределение профиля принтера по printer_model внутри 3MF. На сервере — в браузере, без
 * отправки файла: он уходит на сервер только с задачей (submitServer).
 */
export async function detectProfile(
  file: File,
  profiles: PrinterProfile[],
  signal?: AbortSignal,
  onProgress?: UploadProgress
): Promise<DetectProfileResponse> {
  if (standalone || serverMode) return detectInBrowser(file, profiles, standalone);
  // Локально STL определять нечего (принтер выбирает пользователь): без лишней отправки файла.
  if (isStlName(file.name)) return { profileId: null, printerModel: null, kind: 'stl', projectBed: null };
  const form = new FormData();
  form.append('file', file);
  const result = await api.postForm<Partial<DetectProfileResponse>>('/profiles/detect', form, signal, onProgress);
  return {
    profileId: result?.profileId ?? null,
    printerModel: result?.printerModel ?? null,
    kind: result?.kind ?? '3mf',
    projectBed: result?.projectBed ?? null,
  };
}

export async function startPackJob(form: FormData, flow?: Submission): Promise<StartJobResponse> {
  return serverMode ? submitServer('PACK', form, flow) : api.postForm<StartJobResponse>('/pack/jobs', form);
}

export async function startScheduleJob(form: FormData, flow?: Submission): Promise<StartJobResponse> {
  if (standalone) {
    const profile=(await fetchProfiles()).find(p=>p.id===form.get('profileId'));
    if(!profile) throw new Error(tr('Не найден профиль принтера в файле'));
    const file=await scheduleSource(form,profile);
    const packerProfile=await fetchPackerProfile(profile.id,null,flow?.signal);
    flow?.signal.throwIfAborted();
    return {jobId:startLocalSchedule({form,file,profile,packerProfile,params:null})};
  }
  return serverMode ? submitServer('SCHEDULE', form, flow) : api.postForm<StartJobResponse>('/schedule/jobs', form);
}

export async function startCalibrationJob(form: FormData, flow?: Submission): Promise<StartJobResponse> {
  return serverMode ? submitServer('CALIBRATION', form, flow) : api.postForm<StartJobResponse>('/calibration/jobs', form);
}

export async function getJob(id: string, signal?: AbortSignal): Promise<JobStatusResponse> {
  if (isLocalJobId(id)) {
    const local = await localJobStatus(id);
    if (!local) throw new ApiError(tr('Задачи нет в этом браузере'), 'NOT_FOUND', 404);
    return local;
  }
  return serverMode
    ? serverApi.get<JobStatusResponse>(
        `/jobs/${encodeURIComponent(id)}?debug=${new URLSearchParams(location.search).get('debug') === 'true'}`,
        signal
      )
    : api.get<JobStatusResponse>(`/jobs/${encodeURIComponent(id)}`, signal);
}

export function cancelJob(id: string): Promise<void> {
  return serverMode && !isLocalJobId(id) ? cancelServerJob(id) : deleteJob(id);
}

export async function deleteJob(id: string): Promise<void> {
  // Идущую в браузере — остановить; законченная остаётся в «На этом компьютере», пока её не удалят там.
  if (isLocalJobId(id)) {
    if (!cancelLocalJob(id)) await deleteLocalJob(id);
    return;
  }
  return serverMode
    ? serverApi.delete(`/jobs/${encodeURIComponent(id)}`)
    : api.delete(`/jobs/${encodeURIComponent(id)}`);
}

const uploadedFiles = new WeakMap<File, string>();
const pendingRequests = new WeakMap<FormData, string>();
async function submitServer(kind: 'PACK' | 'SCHEDULE' | 'CALIBRATION', form: FormData, flow?: Submission): Promise<StartJobResponse> {
  const file = form.get('file');
  let fileId: string | undefined;
  if (file instanceof File) {
    fileId = uploadedFiles.get(file) ?? await uploadFile(file, flow);
    uploadedFiles.set(file, fileId);
  }
  const body: Record<string, unknown> = { kind };
  // Свой стол: в локальном API — поля custom*, в серверном — объект customBed.
  const customBed: Record<string, number> = {};
  for (const [name, value] of form.entries()) {
    if (name === 'file') continue;
    if (name.startsWith('custom')) {
      customBed[name.slice('custom'.length).toLowerCase()] = Number(value);
      continue;
    }
    body[name] = [
      'clearance',
      'attempts',
      'edgeMargin',
      'towerWidth',
      'turnaroundMin',
      'prepMin',
      'timeWindowHours',
      'changeSeconds',
      'timeMarginPct',
      'supportOverlapMm',
      'orientationDeg',
    ].includes(name)
      ? Number(value)
      : name === 'amsCorrection' || name === 'autoOrient'
        ? value === 'true'
        : value;
  }
  if (Object.keys(customBed).length > 0) body.customBed = customBed;
  if (fileId) body.fileId = fileId;
  let key = pendingRequests.get(form);
  if (!key) {
    key = randomId();
    pendingRequests.set(form, key);
  }
  const created = await enqueueJob(body, key, flow);
  rememberAccess(created);
  return created;
}

/**
 * Ключ просмотра задачи (сервер отдаёт его один раз, при создании): по ссылке с ним задачу видит
 * и тот, у кого нет сессии владельца. Живёт до закрытия вкладки.
 */
function rememberAccess(created: { jobId: string; readToken?: string }): void {
  if (created.readToken) sessionStorage.setItem(`access:${created.jobId}`, created.readToken);
}

/** Ссылка на рабочую область задачи; на сервере — с ключом просмотра, если он у этой вкладки есть. */
export function jobLink(jobId: string): string {
  const token = serverMode ? sessionStorage.getItem(`access:${jobId}`) : null;
  return `${location.origin}/pack/${jobId}${token ? `#access=${token}` : ''}`;
}

/** Исходный файл задачи (тот же 3MF/STL, что получил пакер): сцена задачи, открытой по ссылке. */
export async function downloadJobInput(jobId: string, name: string, signal?: AbortSignal): Promise<File> {
  if (isLocalJobId(jobId)) {
    const local = await localJobInput(jobId);
    if (!local) throw new Error(tr('Файла задачи нет в этом браузере'));
    return local;
  }
  if (standalone) throw new Error(tr('Задачи нет в этом браузере'));
  const id = encodeURIComponent(jobId);
  const url = serverMode
    ? (await serverApi.post<{ url: string }>(`/jobs/${id}/input/download`, {}, signal)).url
    : `/api/jobs/${id}/input`;
  const response = await fetch(url, { signal });
  if (!response.ok) throw new Error(tr('Не удалось получить файл задачи'));
  return new File([await response.blob()], name);
}

/** Скачать артефакт: локально — прямая ссылка, на сервере — подписанная ссылка хранилища. */
export async function downloadArtifact(artifact: JobArtifact): Promise<void> {
  if (isLocalDownload(artifact.downloadUrl)) {
    const local = await localDownload(artifact.downloadUrl);
    if (!local) throw new Error(tr('Файла нет в этом браузере'));
    saveBlob(local.blob, local.name);
    return;
  }
  if (!serverMode) return api.download(artifact.downloadUrl, artifact.name);
  const { url } = await serverApi.post<{ url: string }>(artifact.downloadUrl.replace('/api/v2', ''));
  location.href = url;
}

/** Сохранить файл из памяти браузера (результат задачи, посчитанной на компьютере). */
function saveBlob(blob: Blob, name: string): void {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.click();
  // Ссылку отпускаем после того, как браузер начал скачивание.
  setTimeout(() => URL.revokeObjectURL(url), 0);
}

/** Серверная сторона оценки «где считать» (живые данные исполнителя и очереди); не на сервере — null. */
export async function fetchCompute(
  profileId: string,
  precision: PackPrecision,
  signal?: AbortSignal
): Promise<ServerCompute | null> {
  if (!serverMode) return null;
  const query = new URLSearchParams({ profileId, precision });
  return serverApi.get<ServerCompute>(`/compute?${query}`, signal);
}

/** JSON профиля для `--profile` пакера в браузере — тот же, что получила бы задача на сервере. */
export async function fetchPackerProfile(
  profileId: string,
  slicer: string | null,
  signal?: AbortSignal,
  alias?: string
): Promise<Uint8Array> {
  if (standalone) {
    // 3MF uses its native profile; slicer selection only applies to STL.
    const { packer } = await freeCatalog();
    if (slicer || !Object.hasOwn(packer, profileId)) throw new Error(tr('Не удалось получить профиль принтера для расчёта'));
    const profile = packer[profileId] as { printer_name: string };
    if (alias && vendorName(alias) !== profile.printer_name) throw new Error(tr('Не найден профиль принтера в файле'));
    // Keep the slicer's actual model name. Do not edit the project or mutate the shared catalog.
    return new TextEncoder().encode(JSON.stringify(alias ? { ...profile, printer_name: alias } : profile));
  }
  const query = new URLSearchParams({ slicer: slicer ?? '' });
  const response = await fetch(`/api/v2/profiles/${encodeURIComponent(profileId)}/packer-profile?${query}`, {
    credentials: 'same-origin',
    signal,
  });
  if (!response.ok) throw new Error(tr('Не удалось получить профиль принтера для расчёта'));
  return new Uint8Array(await response.arrayBuffer());
}
