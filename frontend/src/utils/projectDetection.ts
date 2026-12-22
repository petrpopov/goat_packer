import { tr } from '@/i18n';
/**
 * Принтер и стол 3MF — в браузере, без отправки файла: файл уходит на сервер только по
 * «Упаковать на сервере». Правила — те же, что у сервера (OrcaBed.kt — порт orca_presets,
 * ProfileService.detect): один и тот же файл везде даёт один профиль и один стол.
 */
import { strFromU8, unzipSync } from 'fflate';
import type { DetectProfileResponse, PrinterProfile, ProjectBed } from '@/api/types';
import { isStlName } from './printers';

const SETTINGS_ENTRY = 'Metadata/project_settings.config';
const OBJECT_SETTINGS = 'Metadata/model_settings.config';
/** Точки ближе друг к другу считаются одной (OrcaBed.EPSILON). */
const EPSILON = 1e-6;
const RECTANGLE_CORNERS = 4;

type Settings = Record<string, unknown>;
type Point = [number, number];

/** Routing hint only, not a second support model. The worker resolves the actual build
 * object's overrides. If object/part metadata could enable Hybrid, defer to it rather
 * than silently choosing the less dense browser prediction. Never inflate mesh XML here. */
function needsProbeServer(settings: Settings, overrides: string): boolean {
  const text = (v: unknown) => String(Array.isArray(v) ? v[0] : v).trim();
  const needsProbes = (enable: unknown, style: unknown) =>
    ['true', '1'].includes(text(enable)) && text(style) === 'tree_hybrid';
  if (needsProbes(settings.enable_support, settings.support_style)) return true;
  if (!/support_style|enable_support|&#/.test(overrides)) return false;
  // Read only the small settings XML. Multiple objects are ambiguous for this hint;
  // the worker selects the actual one by build-item ID. No object name or paint tag is a setting.
  if (typeof DOMParser === 'undefined') return true;
  const xml = new DOMParser().parseFromString(overrides, 'application/xml');
  if (xml.querySelector('parsererror')) return true;
  return Array.from(xml.getElementsByTagNameNS('*', 'object')).some((object) => {
    let style = settings.support_style;
    let enable = settings.enable_support;
    for (const metadata of object.children) {
      if (metadata.localName !== 'metadata') continue;
      if (metadata.getAttribute('key') === 'support_style') style = metadata.getAttribute('value');
      if (metadata.getAttribute('key') === 'enable_support') enable = metadata.getAttribute('value');
    }
    return needsProbes(enable, style);
  });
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
  if (points.length === 5 && points[0][0] === points[4][0] && points[0][1] === points[4][1]) {
    points = points.slice(0, 4);
  }
  if (new Set(points.map(([x, y]) => x + ':' + y)).size !== RECTANGLE_CORNERS) return null;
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

// Only exact vendor names whose beds and exclusion lists match the corresponding
// Orca presets. For these short names also require the original XY bounds.
export function vendorName(name: string): string | null {
  if (/^(Q1 Pro|Q2C?|X-(?:Max [34]|Plus [345]|Smart [35]))$/.test(name)) return 'Qidi ' + name;
  if (name === 'SPARKX i7') return 'Creality SPARKX i7';
  const sonic = /^Creality Sonic_(Ender-[35] S1)$/.exec(name);
  return sonic ? 'Creality ' + sonic[1] + ' Sonic' : null;
}

export async function detectInBrowser(file: File, profiles: PrinterProfile[], free = false): Promise<DetectProfileResponse> {
  if (isStlName(file.name)) return { profileId: null, printerModel: null, kind: 'stl', projectBed: null };
  let oversizedOverrides = false;
  const entries = unzipSync(new Uint8Array(await file.arrayBuffer()), {
    filter: (entry) => {
      if (entry.name !== OBJECT_SETTINGS) return entry.name === SETTINGS_ENTRY;
      oversizedOverrides = entry.originalSize > 8 * 1024 * 1024;
      return !oversizedOverrides;
    },
  });
  const raw = entries[SETTINGS_ENTRY];
  if (!raw) throw new Error(tr('В 3MF нет настроек слайсера (Metadata/project_settings.config)'));
  const settings: Settings = JSON.parse(strFromU8(raw));
  if (!settings || typeof settings !== 'object' || Array.isArray(settings))
    throw new Error(tr('Некорректные настройки 3MF'));
  const needsSupportProbes =
    oversizedOverrides ||
    needsProbeServer(settings, entries[OBJECT_SETTINGS] ? strFromU8(entries[OBJECT_SETTINGS]) : '');
  const printerModel =
    typeof settings.printer_model === 'string' && settings.printer_model.trim() ? settings.printer_model.trim() : null;
  let profileId = printerModel ? matchProfile(printerModel, profiles) : null;
  let alias: string | undefined;
  if (free && printerModel && !profileId) {
    const canonical = vendorName(printerModel);
    const profile = profiles.find((p) => p.name === canonical);
    const bed = projectBed(settings);
    if (profile && bed && bed.printableArea.every((v, i) => Math.abs(v - profile.printableArea[i]) < EPSILON)) {
      profileId = profile.id;
      alias = printerModel;
    }
  }
  return {
    profileId,
    printerModel,
    kind: '3mf',
    projectBed: profileId === null ? projectBed(settings) : null,
    ...(alias ? { alias } : {}),
    ...(needsSupportProbes ? { needsSupportProbes: true } : {}),
  };
}
