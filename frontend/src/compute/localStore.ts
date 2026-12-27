import { isMeasurementKey } from './measurements';
import type { Execution } from './threads';
import { tr } from '@/i18n';
/**
 * IndexedDB этого браузера: задачи, посчитанные на компьютере (вход, результат, лог), и кэш
 * пакера (`--cache-dir`: модели поддержек, огибающие, раскладки) между задачами. На сервер
 * отсюда ничего не уходит.
 */
import type { JobStage, PackJobInfo, PackLayout, PackParamsView, PrinterProfile, ScheduleInfo } from '../api/types';

// Общая база прежних версий остаётся на диске. У её записей нет владельца:
// приписать их первому вошедшему на общем компьютере нельзя.
let dbName: string | null = null;
export function bindLocalOwner(id: string) {
  const next = `goat-local:${id}`;
  if (dbName && next !== dbName) {
    // В другой вкладке сменился аккаунт; очищаем также живые задачи и кэши React Query.
    location.reload();
    throw new Error(tr('Аккаунт изменился'));
  }
  dbName = next;
}
const DB_VERSION = 1;
const JOBS = 'jobs';
const CACHE = 'cache';
/**
 * Кэш пакера держится в этих пределах, старые записи уходят первыми. Весь кэш грузится в память
 * каждой задачи, поэтому предел скромный: запись модели поддержек ~1.3 МБ, раскладки — килобайты.
 */
const CACHE_LIMIT_BYTES = 100 * 1024 ** 2;

export type LocalJobStatus = 'RUNNING' | 'SUCCEEDED' | 'FAILED' | 'CANCELLED';

export interface LocalJobRecord {
  execution?:Execution;
  /** Old records predate browser scheduling and are always pack jobs. */
  kind?: 'pack' | 'schedule';
  schedule?: ScheduleInfo | null;
  jobId: string;
  originalName: string;
  createdAt: string;
  finishedAt: string | null;
  status: LocalJobStatus;
  error: string | null;
  profile: PrinterProfile | null;
  params: PackParamsView | null;
  pack: PackJobInfo | null;
  layout: PackLayout | null;
  stage: JobStage | null;
  input: Blob;
  /** Файлы результата по именам (packed.3mf, packed.verification.json, log.txt). */
  outputs: Record<string, Blob>;
  seconds: number | null;
}

interface CacheEntry {
  name: string;
  bytes: Uint8Array;
  usedAt: number;
}

let opened: Promise<IDBDatabase> | null = null;

function database(): Promise<IDBDatabase> {
  if (!dbName) throw new Error(tr('Войдите, чтобы открыть локальные задачи'));
  const name = dbName;
  opened ??= new Promise((resolve, reject) => {
    const request = indexedDB.open(name, DB_VERSION);
    request.onupgradeneeded = () => {
      request.result.createObjectStore(JOBS, { keyPath: 'jobId' });
      request.result.createObjectStore(CACHE, { keyPath: 'name' });
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => {
      opened = null;
      reject(request.error);
    };
  });
  return opened;
}

function done<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

async function store(name: string, mode: IDBTransactionMode): Promise<IDBObjectStore> {
  return (await database()).transaction(name, mode).objectStore(name);
}

export async function saveLocalJob(job: LocalJobRecord): Promise<void> {
  await done((await store(JOBS, 'readwrite')).put(job));
}

export async function loadLocalJob(jobId: string): Promise<LocalJobRecord | null> {
  return ((await done((await store(JOBS, 'readonly')).get(jobId))) as LocalJobRecord | undefined) ?? null;
}

export async function listLocalJobs(): Promise<LocalJobRecord[]> {
  const jobs = (await done((await store(JOBS, 'readonly')).getAll())) as LocalJobRecord[];
  return jobs.sort((a, b) => b.createdAt.localeCompare(a.createdAt));
}

export async function deleteLocalJob(jobId: string): Promise<void> {
  await done((await store(JOBS, 'readwrite')).delete(jobId));
}

/** Файлы кэша пакера: путь в ФС ядра → содержимое. */
export async function loadPackerCache(dir: string): Promise<Record<string, Uint8Array>> {
  const entries = (await done((await store(CACHE, 'readonly')).getAll())) as CacheEntry[];
  return Object.fromEntries(entries.map((entry) => [`${dir}/${entry.name}`, entry.bytes]));
}

/**
 * Дописывает файлы кэша, которых не было до задачи (`known` — пути, загруженные в неё), и обрезает
 * кэш до предела по времени записи.
 */
export async function savePackerCache(
  dir: string,
  files: Record<string, Uint8Array>,
  known: Set<string>
): Promise<void> {
  const now = Date.now();
  const pending: CacheEntry[] = [];
  for (const [path, bytes] of Object.entries(files)) {
    const name = path.slice(dir.length + 1);
    if (path.startsWith(`${dir}/`) && !known.has(path) && !isMeasurementKey(name)) {
      pending.push({ name, bytes, usedAt: now });
    }
  }
  // On a cache hit there is nothing to evict. Avoid cloning the entire
  // cache and installed measurements a second time just to find that out.
  if (!pending.length) return;
  const cache = await store(CACHE, 'readwrite');
  for (const entry of pending) cache.put(entry);
  const entries = ((await done(cache.getAll())) as CacheEntry[]).sort((a, b) => b.usedAt - a.usedAt);
  let total = 0;
  for (const entry of entries) {
    if (isMeasurementKey(entry.name)) continue;
    total += entry.bytes.byteLength;
    if (total > CACHE_LIMIT_BYTES) cache.delete(entry.name);
  }
}

/** Explicitly installed measurements must not disappear as prediction caches rotate. */
export async function measurementCount(): Promise<number> {
  return (await done((await store(CACHE, 'readonly')).getAllKeys())).filter(isMeasurementKey).length;
}

export async function replaceMeasurements(files: Record<string, Uint8Array>) {
  const db = await database();
  const tx = db.transaction(CACHE, 'readwrite');
  const cache = tx.objectStore(CACHE);
  const complete = new Promise<void>((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onabort = () => reject(tx.error);
  });
  const request = cache.getAllKeys();
  request.onsuccess = () => {
    const keys = request.result;
    for (const key of keys.filter(isMeasurementKey)) cache.delete(key);
    for (const [name, bytes] of Object.entries(files)) {
      if (isMeasurementKey(name)) cache.put({ name, bytes, usedAt: Date.now() } satisfies CacheEntry);
    }
  };
  await complete;
}
