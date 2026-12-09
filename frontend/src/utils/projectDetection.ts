/**
 * Принтер и стол 3MF — в браузере, без отправки файла: файл уходит на сервер только по
 * «Упаковать на сервере». Правила — те же, что у сервера (OrcaBed.kt — порт orca_presets,
 * ProfileService.detect): один и тот же файл везде даёт один профиль и один стол.
 */
import { strFromU8, unzipSync } from 'fflate';
import type { DetectProfileResponse, PrinterProfile, ProjectBed } from '@/api/types';
import { isStlName } from './printers';

const SETTINGS_ENTRY = 'Metadata/project_settings.config';
/** Точки ближе друг к другу считаются одной (OrcaBed.EPSILON). */
const EPSILON = 1e-6;
const RECTANGLE_CORNERS = 4;

type Settings = Record<string, unknown>;
type Point = [number, number];

/** project_settings.config проекта; null — файла нет или он не JSON-объект. */
export function readProjectSettings(archive: Uint8Array): Settings | null {
  const entries = unzipSync(archive, { filter: (entry) => entry.name === SETTINGS_ENTRY });
  const raw = entries[SETTINGS_ENTRY];
  if (!raw) return null;
  try {
    const settings: unknown = JSON.parse(strFromU8(raw));
    return settings && typeof settings === 'object' && !Array.isArray(settings) ? (settings as Settings) : null;
  } catch {
    return null;
  }
}

/** Список строк ["0x0","256x0",…] или одна строка "0x0,256x0,…"; null — не точки. */
export function bedPoints(value: unknown): Point[] | null {
  const items = Array.isArray(value)
    ? value.filter((item): item is string => typeof item === 'string')
    : typeof value === 'string'
      ? value.split(',')
      : null;
  if (!items) return null;
  const points: Point[] = [];
  for (const item of items) {
    const parts = item.trim().split('x');
    if (parts.length !== 2) return null;
    const [x, y] = parts.map((part) => (part.trim() === '' ? NaN : Number(part.trim())));
    if (!Number.isFinite(x) || !Number.isFinite(y)) return null;
    points.push([x, y]);
  }
  return points;
}

function distinct(values: number[]): number[] {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted.filter((value, i) => i === 0 || value - sorted[i - 1] > EPSILON);
}

/** [x0,y0,x1,y1], только если точки — ровно осевой прямоугольник. */
export function bedRect(points: Point[]): number[] | null {
  const xs = distinct(points.map(([x]) => x));
  const ys = distinct(points.map(([, y]) => y));
  return points.length === RECTANGLE_CORNERS && xs.length === 2 && ys.length === 2
    ? [xs[0], ys[0], xs[1], ys[1]]
    : null;
}

/** bed_exclude_area → его габарит; вырожденный ("0x0") — нет зоны. */
export function bedExclusions(value: unknown): number[][] {
  const points = bedPoints(value);
  if (!points || points.length < 3) return [];
  const xs = points.map(([x]) => x);
  const ys = points.map(([, y]) => y);
  const [minX, maxX, minY, maxY] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  return maxX - minX < EPSILON || maxY - minY < EPSILON ? [] : [[minX, minY, maxX, maxY]];
}

export function projectBed(settings: Settings): ProjectBed | null {
  const points = bedPoints(settings.printable_area);
  const area = points ? bedRect(points) : null;
  if (!area) return null;
  const rawHeight = Array.isArray(settings.printable_height) ? settings.printable_height[0] : settings.printable_height;
  const height =
    typeof rawHeight === 'number' ? rawHeight : typeof rawHeight === 'string' ? Number(rawHeight.trim()) : NaN;
  return {
    printableArea: area,
    exclusionRectangles: bedExclusions(settings.bed_exclude_area),
    printableHeight: Number.isFinite(height) && height > 0 ? height : null,
  };
}

/** Профиль каталога по printer_model: точное имя или имя с вариантом после пробела, только однозначно. */
export function matchProfile(printerModel: string, profiles: PrinterProfile[]): string | null {
  const model = printerModel.toLowerCase();
  const exact = profiles.filter((profile) => profile.name.toLowerCase() === model);
  const matches =
    exact.length > 0 ? exact : profiles.filter((profile) => model.startsWith(profile.name.toLowerCase() + ' '));
  return matches.length === 1 ? matches[0].id : null;
}

export async function detectInBrowser(file: File, profiles: PrinterProfile[]): Promise<DetectProfileResponse> {
  if (isStlName(file.name)) return { profileId: null, printerModel: null, kind: 'stl', projectBed: null };
  const settings = readProjectSettings(new Uint8Array(await file.arrayBuffer()));
  if (!settings) throw new Error('В 3MF нет настроек слайсера (Metadata/project_settings.config)');
  const printerModel =
    typeof settings.printer_model === 'string' && settings.printer_model.trim() ? settings.printer_model.trim() : null;
  const profileId = printerModel ? matchProfile(printerModel, profiles) : null;
  return { profileId, printerModel, kind: '3mf', projectBed: profileId === null ? projectBed(settings) : null };
}
