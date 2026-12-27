import type { Execution } from '../compute/threads';
/** Контракт API бэкенда Goat Packer. */

export type SlicerKind = string;

export interface PrinterProfile {
  id: string;
  name: string;
  /** Производитель для группировки в выборе принтера; бэкенд отдаёт всегда, опционально ради старых ответов (запасной путь — utils/printers vendorOf). */
  vendor?: string;
  slicerKind: SlicerKind;
  bedWidthMm: number;
  bedDepthMm: number;
  edgeMarginMm: number;
  supportsNozzleClean: boolean;
  packingOnly?: boolean;
  /** Реальная длительность смены прутка AMS, с; нет/null — принтеру коррекция не нужна (тулчейнджер). */
  filamentChangeSeconds?: number | null;
  /** [x0, y0, x1, y1], мм. */
  printableArea: number[];
  exclusionRectangles: number[][];
  /** Упрощённый контур пластины; null — прямоугольник области. */
  plateOutline: number[][] | null;
  /** Слайсеры, в которых можно печатать STL (умолчание первым); нет — только slicerKind (старый бэкенд). */
  slicers?: SlicerOption[];
}

/** Слайсер принтера: kind — bambu|orca, gui — GUI, где открывают стол (`snapmaker-orca-2.4`; '' — не назван). */
export interface SlicerOption {
  kind: SlicerKind;
  gui: string;
}

/** Ответ /api/profiles/detect. printerModel — принтер, записанный в файле (для понятных ошибок). */
export interface DetectProfileResponse {
  /** Browser-side route hint: only a native job can measure the supports of a new upload. */
  needsSupportProbes?: boolean;
  alias?: string;
  profileId: string | null;
  printerModel: string | null;
  /** 'stl' — сетка без настроек слайсера: принтер выбирает пользователь. Нет поля — старый бэкенд, 3MF. */
  kind?: UploadKind;
  /** Стол из настроек 3MF, когда принтер не распознан (profileId = null); иначе null/нет. */
  projectBed?: ProjectBed | null;
}

/** Стол, прочитанный из project_settings.config 3MF неизвестного принтера (мм, координаты стола). */
export interface ProjectBed {
  /** [x0, y0, x1, y1]. */
  printableArea: number[];
  /** Прямоугольники [x0, y0, x1, y1]; многоугольник из проекта — его габарит. */
  exclusionRectangles: number[][];
  /** null — высоты в проекте нет. */
  printableHeight: number | null;
}

export type UploadKind = '3mf' | 'stl';

export type JobKind = 'pack' | 'schedule' | 'calibration';

export type JobStatus =
  'QUEUED' | 'RUNNING' | 'FINALIZING' | 'LOST' | 'RETRY_WAIT' | 'SUCCEEDED' | 'FAILED' | 'CANCELLED' | 'EXPIRED';

export type JobPhase =
  | 'upload'
  | 'probe'
  | 'packing'
  | 'assembling'
  | 'slicing'
  | 'repacking'
  | 'estimating'
  | 'benchmark'
  | 'optimizing'
  | 'writing'
  | 'cleanup';

/** Этапы colored_3mf_packer (stage-события протокола прогресса). */
export type PackStageId =
  | 'probe_slice'
  | 'estimating'
  | 'scheduling'
  | 'geometry'
  | 'orientation'
  | 'modelling'
  | 'packing'
  | 'sample_slice'
  | 'assembling'
  | 'final_slice'
  | 'gcode_check'
  | 'repacking'
  | 'window_slice'
  | 'writing';

/** Пройденный (или идущий: endedAtMs null) заход в этап; время — часы исполнителя. */
export interface StageSpan {
  id: PackStageId | string;
  attempt: number;
  startedAtMs: number;
  endedAtMs: number | null;
  /** Итог шагов этапа («0°: 5 прогонов · 180°: из кэша», «сетка 0,25 → 0,2 мм»); у старых задач нет. */
  note?: string | null;
}

/** Этап упаковки: текущий, пока задача идёт, и последний — после её завершения. */
export interface JobStage {
  id: PackStageId | string;
  startedAtMs: number;
  /** Сколько этап идёт на момент ответа сервера, с. */
  elapsedSeconds: number;
  /** Оценка длительности этапа от пакера, с; null — оценки нет. */
  expectedSeconds: number | null;
  objects: number | null;
  /** Номер захода в этап (нарезки под окно времени повторяются). */
  attempt: number;
  /** Пройденные этапы в порядке первого захода, включая текущий. */
  visited: string[];
  /** Последняя английская строка пакера — вторичная подробность. */
  detail: string | null;
  /** Все заходы в этапы по порядку (у старых задач поля нет). */
  history?: StageSpan[];
  stepDetail?: import('../utils/stageDetail').StageDetail | null;
  /** Живая подпись шага внутри этапа («поворот 180° · прогон 3 (до 8)»); null — пакер шагов не шлёт. */
  label?: string | null;
  /** Этапы, намеченные пакером на этот запуск; пусто/нет — план не известен (старый пакер). */
  planned?: string[];
}

export interface JobArtifact {
  name: string;
  sizeBytes: number;
  downloadUrl: string;
}

/** Оценка времени записанного стола (из блока time отчёта упаковщика). */
export interface PackTimeInfo {
  source?: 'model' | 'slice';
  /** Окно печати, ч; null — окно не задавалось. */
  windowHours?: number | null;
  marginPct: number;
  /** Реальная длительность смены, с; null — коррекция смен выключена. */
  realChangeSeconds?: number | null;
  /** Объектов на записанном столе. */
  chosenCount: number;
  /** Объектов на полном (максимальном) столе. */
  fullCount: number;
  /** Скорректированное время печати записанного стола, с. */
  correctedSeconds: number;
}

export interface PackJobInfo {
  objectCount: number;
  profileId: string;
  clearanceMm: number;
  time?: PackTimeInfo | null;
  /** У модели обнаружены поддержки — поворот заблокирован; нет поля — старый пакер. */
  supportsDetected?: boolean | null;
  /** Откуда взяты контуры: 'model', 'probe' (в том числе из кэша) или 'saved_probe'. */
  supportSource?: string | null;
  supportModel?: string | null;
  autoTowerWidthMm?: number;
  /** Допустимое перекрытие поддержек, мм; null — без ограничений. */
  supportOverlapMm?: number | null;
  /** Башня очистки, которую поставил пакер; null/нет поля — башни нет (или старый бэкенд). */
  tower?: PackTowerInfo | null;
  /** Сборка слайсера, на которую рассчитан стол («Bambu Studio 02.09.01.70»); нет поля — старый пакер. */
  targetSlicer?: string | null;
  /** Добавочный поворот пластины при автоподборе; null у фиксированного угла. */
  orientationDeg?: number | null;
  /** Расчёт поддержек: precise|fast; нет поля — старый пакер. */
  precision?: PackPrecision | null;
}

/** Расчёт поддержек пакера (--precision). */
export type PackPrecision = 'precise' | 'fast';

/** Угол башни очистки (wipe_tower_x/y) и её размер, мм, координаты стола. */
export interface PackTowerInfo {
  anchorXMm: number;
  anchorYMm: number;
  widthMm: number | null;
  depthMm: number | null;
}

/** Итог задачи калибровки AMS: значения calibration.json и текст instructions.md. */
export interface CalibrationInfo {
  profileId: string;
  variant: string;
  changesExpected: number;
  source?: 'model' | 'slice';
  changesSliced: number | null;
  estimateASeconds: number;
  estimateBSeconds: number;
  slicerChangeSeconds: number;
  instructions: string;
}

export interface ScheduleJobEntry {
  sequence: number;
  batchSize: number;
  startClock: string;
  endClock: string;
  startSeconds: number;
  endSeconds: number;
  slicerSeconds: number;
  preparationSeconds: number;
  filamentGrams: number;
  cumulativeObjects: number;
  overnight: boolean;
}

export interface SchedulePlate {
  label: string;
  objectCount: number;
}

export interface ScheduleInfo {
  source?: 'model' | 'slice';
  printer: string;
  totalObjects: number;
  totalFilamentGrams: number;
  completionClock: string;
  jobs: ScheduleJobEntry[];
  plates: SchedulePlate[];
}

/** layout-событие пакера: контур (мм, вокруг центра габарита модели) и позиции копий. */
export interface PackLayout {
  source: 'pack' | 'repack' | 'window';
  objects: number;
  /** usable bed [x0, y0, x1, y1], мм. */
  bed: number[];
  keepouts: number[][];
  tower: number[] | null;
  /** Замкнутые кольца even-odd, крупнейшее первым. */
  footprint: [number, number][][];
  /** Новые контуры до поворота; старые события присылали контур первого класса. */
  footprint_frame?: 'object';
  /** [x_mm, y_mm, angle_deg] — центр габарита модели и поворот против часовой. */
  placements: [number, number, number][];
  /** Допуск упрощения контура (RDP), мм. */
  epsilon_mm?: number;
}

/** Параметры упаковки задачи, как их отправили (бэкенд: PackParamsDto); у доводки — родителя. */
export interface PackParamsView {
  clearance: number;
  /** dense — все методы, grid — ровные решётки; search — так записаны задачи до 2026-11-17 (= dense). */
  layout: 'dense' | 'grid' | 'search';
  /** Расчёт поддержек; нет поля — старый бэкенд (точный). */
  precision?: PackPrecision;
  autoOrient?: boolean;
  orientationDeg?: number | null;
  /** Free: second pair of orientations, relative to a fixed plate turn. */
  extraRotationDeg?: number | null;
  supportMethod?: 'auto' | 'probe' | 'model';
  /** Спецификация чистки сопла пакера; '' — выключена. */
  nozzleClean: string;
  edgeMargin: number | null;
  /** Ширина черновой башни, мм; null/нет — дефолт пакера или старый бэкенд. */
  towerWidth?: number | null;
  timeWindowHours: number | null;
  timeMarginPct: number | null;
  amsCorrection: boolean;
  changeSeconds: number | null;
  supportOverlapMm: number | null;
  customBed: { width: number; depth: number; height: number; margin: number } | null;
  /** Слайсер STL-задачи (bambu|orca); null/нет — вход 3MF или старый бэкенд. */
  slicer?: string | null;
}

export interface JobStatusResponse {
  execution?:Execution;
  activeWorkers?:number;
  canManage?: boolean;
  originalName?: string;
  queuePosition?: number | null;
  estimatedWaitSeconds?: number | null;
  estimatedWaitFromSeconds?: number | null;
  estimatedWaitToSeconds?: number | null;
  estimateReason?: string;
  expiresAt?: string | null;
  jobId: string;
  kind: JobKind;
  status: JobStatus;
  phase: JobPhase | null;
  progressPercent: number;
  phaseMessage: string | null;
  error: string | null;
  createdAt: string;
  finishedAt: string | null;
  artifacts: JobArtifact[];
  pack: PackJobInfo | null;
  /** Принтер pack-задачи (как в /profiles; свой стол — id custom); null — не упаковка или профиль исчез. */
  profile?: PrinterProfile | null;
  params?: PackParamsView | null;
  schedule: ScheduleInfo | null;
  calibration?: CalibrationInfo | null;
  stage?: JobStage | null;
  /** Последняя раскладка пакера; остаётся и после успеха. */
  layout?: PackLayout | null;
  /** Когда клиент получил этот ответ (Date.now()); проставляет useJob для локального отсчёта времени. */
  receivedAtMs?: number;
}

export interface StartJobResponse {
  jobId: string;
}

// ───── Серверный режим: сессия, «Мои задачи», админка (/api/v2) ─────

export interface Session {
  id: string;
  kind: 'USER';
  login: string;
  role: 'USER' | 'ADMIN';
  storageQuotaBytes: number;
}

export interface PageOf<T> {
  items: T[];
  total: number;
}

/** Исходник, загруженный в профиль (RECEIVING — ещё принимается). */
export interface UploadedFile {
  queuePosition?: number;
  fileId: string;
  originalName: string;
  sizeBytes: number;
  state: string;
}

// The admin list also contains legacy guest owners even though they can no longer sign in.
export interface AdminUser extends Omit<Session, 'kind' | 'login'> {
  kind: 'USER' | 'GUEST';
  login: string | null;
  blocked: boolean;
  blockReason: string | null;
  createdAt: string;
  lastSeenAt: string;
  storageUsedBytes: number;
  resetRequired: boolean;
}

export interface WorkerState {
  id: string;
  cpuLimit: number;
  memoryLimitBytes: number;
  capacity: number;
  activeCount: number;
  lastSeenAt: string;
  mode: string;
}

export interface SystemState {
  configuredParallelism: number;
  effectiveParallelism: number;
  paused: boolean;
  activeJobs: number;
  queuedJobs: number;
  workers: WorkerState[];
  storageUsedBytes: number;
  storageLimitBytes: number;
  apiAvailableProcessors: number;
  apiHeapMaxBytes: number;
}

export interface AuditEntry {
  id: string;
  action: string;
  targetId: string | null;
  details: string;
  createdAt: string;
}

/** Фильтр списка пользователей в админке: '' — все. */
export type UserKindFilter = '' | 'USER' | 'GUEST';
