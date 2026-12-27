/**
 * Аргументы пакера для задачи в браузере — из тех же полей формы, что получает сервер
 * (packFormData), и по тем же правилам, что CliCommands.pack на бэкенде: одна задача —
 * одна команда, где бы она ни считалась.
 */

/** Пути в файловой системе ядра (имена — как у задачи на сервере, JobArtifacts.kt). */
export const LOCAL_PATHS = {
  input: '/job/input.3mf',
  stl: '/job/input.stl',
  template: '/job/template.3mf',
  profile: '/job/profile.json',
  output: '/job/packed.3mf',
  report: '/job/packed.verification.json',
  workDir: '/job/work',
  cacheDir: '/cache',
} as const;

/** Дефолты CLI, которые сервер не передаёт (PackDefaults.kt). */
const DEFAULT_PRECISION = 'precise';
const DEFAULT_ATTEMPTS = '16000';
const NOZZLE_CLEAN_OFF = 'off';
export const EXTRA_ROTATIONS = [60, 90, -60];

/** Поле формы, которое сервер передал бы пакеру, если оно задано и не пусто. */
function field(form: FormData, name: string): string | null {
  const value = form.get(name);
  return typeof value === 'string' && value.trim() !== '' ? value.trim() : null;
}

export function localPackArgs(form: FormData, stl = false, measured = false): string[] {
  const args = [
    'colored_3mf_packer',
    ...(stl ? ['--web-stl'] : []),
    '--source',
    LOCAL_PATHS.input,
    '--profile',
    LOCAL_PATHS.profile,
    '--output',
    LOCAL_PATHS.output,
    '--work-dir',
    LOCAL_PATHS.workDir,
    '--clearance',
    field(form, 'clearance') ?? '',
    '--attempts',
    DEFAULT_ATTEMPTS,
    '--support-source',
    'offline',
  ];
  const option = (flag: string, value: string | null) => {
    if (value !== null) args.push(flag, value);
  };
  // A raw STL has no support ensemble. A single 0.5 mm search grid avoids
  // expensive fine passes on flat meshes; the requested clearance still applies.
  if (stl) args.push('--resolution', '0.5');
  option('--edge-margin', field(form, 'edgeMargin'));
  option('--tower-width', field(form, 'towerWidth'));
  option('--layout', field(form, 'layout'));
  const extra = Number(field(form, 'extraRotationDeg'));
  if (!stl && field(form, 'autoOrient') !== 'true' && EXTRA_ROTATIONS.includes(extra)) {
    option('--rotations', `0,180,${(360 + extra) % 360},${180 + extra}`);
  }
  option('--orientation', field(form, 'autoOrient') === 'true' ? 'auto' : field(form, 'orientationDeg'));
  const precision = field(form, 'precision');
  if (precision !== null && precision !== DEFAULT_PRECISION) option('--precision', precision);
  const nozzle = field(form, 'nozzleClean');
  if (nozzle !== null && nozzle.toLowerCase() !== NOZZLE_CLEAN_OFF) option('--nozzle-clean', nozzle);
  option('--support-overlap-mm', field(form, 'supportOverlapMm'));
  option('--slicer', field(form, 'slicer'));
  option('--time-window-hours', field(form, 'timeWindowHours'));
  option('--time-margin-pct', field(form, 'timeMarginPct'));
  if (field(form, 'amsCorrection') === 'true') {
    args.push('--ams-correction');
    option('--change-seconds', field(form, 'changeSeconds'));
  }
  option('--cache-dir', LOCAL_PATHS.cacheDir);
  if (!stl && measured) option('--probe-library', LOCAL_PATHS.cacheDir);
  return args;
}
