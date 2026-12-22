import { create } from 'zustand';
import { parseRoute, type Route } from '@/utils/routes';

export type Theme = 'dark' | 'light';

export interface PackHandoff {
  originalName?: string;
  packJobId: string;
  profileId: string;
}

const THEME_KEY = 'goat-packer-theme';
const RAIL_KEY = 'goat-packer-rail';

function readStored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function writeStored(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* приватный режим — просто не сохранится */
  }
}

function readInitialTheme(): Theme {
  return readStored(THEME_KEY) === 'light' ? 'light' : 'dark';
}
function applyTheme(theme: Theme): void {
  document.documentElement.dataset.theme = theme;
}

/** Один раз до рендера: тема без мигания + синхронизация маршрута с кнопками «назад/вперёд». */
export function initTheme(): void {
  applyTheme(readInitialTheme());
  window.addEventListener('popstate', () => useUiStore.setState(routeState(location.pathname)));
}

/**
 * Маршрут и задача упаковки: страница упаковки смонтирована и на других разделах, поэтому открытая
 * задача (/pack/<id>) переживает уход в расписание. Пункт меню «Упаковка» — всегда чистый черновик
 * (newDraft); к задаче возвращают «Мои задачи» и её адрес.
 */
function routeState(path: string): Pick<UiState, 'route'> & Partial<Pick<UiState, 'packJobId'>> {
  const route = parseRoute(path);
  return route.name === 'pack' ? { route, packJobId: route.jobId ?? null } : { route };
}

interface UiState {
  theme: Theme;
  route: Route;
  /** Задача, открытая в упаковке (/pack/<id>); null — черновик новой упаковки. */
  packJobId: string | null;
  /** Сайдбар свёрнут в полосу иконок. */
  rail: boolean;
  /** Результат упаковки, переданный в расписание («В расписание»). */
  packHandoff: PackHandoff | null;
  /** Открыта боковая панель калибровки смены прутка в упаковке. */
  calibOpen: boolean;
  /** Растёт при каждом newDraft: страница упаковки сбрасывает файл и стол черновика. */
  draftNonce: number;
  toggleTheme: () => void;
  toggleRail: () => void;
  navigate: (path: string, options?: { replace?: boolean }) => void;
  /** Чистый черновик упаковки (/pack без файла). */
  newDraft: () => void;
  sendToSchedule: (handoff: PackHandoff) => void;
  setCalibOpen: (open: boolean) => void;
}

export const useUiStore = create<UiState>((set, get) => ({
  theme: readInitialTheme(),
  packJobId: null,
  ...routeState(typeof location === 'undefined' ? '/' : location.pathname),
  rail: readStored(RAIL_KEY) === '1',
  packHandoff: null,
  calibOpen: false,
  draftNonce: 0,
  toggleTheme: () => {
    const next: Theme = get().theme === 'dark' ? 'light' : 'dark';
    applyTheme(next);
    writeStored(THEME_KEY, next);
    set({ theme: next });
  },
  toggleRail: () => {
    const next = !get().rail;
    writeStored(RAIL_KEY, next ? '1' : '0');
    set({ rail: next });
  },
  navigate: (path, options) => {
    const url = new URL(path, location.origin);
    if (url.origin !== location.origin) return;
    if (url.href !== location.href) {
      if (options?.replace) history.replaceState(null, '', url);
      else history.pushState(null, '', url);
    }
    set(routeState(url.pathname));
    if (url.pathname === '/' && url.hash) {
      requestAnimationFrame(() => document.getElementById(url.hash.slice(1))?.scrollIntoView());
    } else window.scrollTo(0, 0);
  },
  newDraft: () => {
    get().navigate('/pack');
    set((state) => ({ draftNonce: state.draftNonce + 1 }));
  },
  sendToSchedule: (handoff) => {
    set({ packHandoff: handoff });
    get().navigate('/schedule');
  },
  setCalibOpen: (open) => set({ calibOpen: open }),
}));
