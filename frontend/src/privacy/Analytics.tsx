import { useEffect, useRef } from 'react';
import { create } from 'zustand';
import { standalone } from '@/api/http';
import { tr } from '@/i18n';
import { useUiStore } from '@/store/useUiStore';
import { createTracker, key, lifetime, pageFor, readChoice, version, type Decision } from './consent';

const settings = {
  host: import.meta.env?.VITE_GOAT_ANALYTICS_HOST,
  website: import.meta.env?.VITE_GOAT_UMAMI_WEBSITE,
  endpoint: import.meta.env?.VITE_GOAT_UMAMI_ENDPOINT,
};
export const configured = Boolean(
  standalone &&
  settings.host &&
  settings.website &&
  settings.endpoint &&
  typeof window !== 'undefined' &&
  window.location.origin === 'https://' + settings.host
);

let storageFailed = false;
const useConsent = create<{ decision: Decision | null; open: boolean }>(() => ({
  decision: configured ? readChoice() : null,
  open: false,
}));
export const openConsent = () => useConsent.setState({ open: true });
const tracker = configured
  ? createTracker(settings, () => useConsent.getState().decision?.allowed === true && readChoice()?.allowed === true)
  : null;

export type FunnelEvent =
  | 'open_sample'
  | 'open_stl'
  | 'open_3mf'
  | 'pack_done'
  | 'download_3mf'
  | 'send_to_schedule'
  | 'click_demo_video';

/** Opt-in privacy-preserving funnel event: never sends filenames, URLs, or identifiers. */
export function trackEvent(name: FunnelEvent) {
  if (!configured || useConsent.getState().decision?.allowed !== true || readChoice()?.allowed !== true) return;
  const url = pageFor(useUiStore.getState().route) ?? '/';
  void fetch(settings.endpoint!, {
    method: 'POST',
    credentials: 'omit',
    referrerPolicy: 'no-referrer',
    redirect: 'error',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ type: 'event', payload: { website: settings.website, hostname: settings.host, url, name } }),
  }).catch(() => undefined);
}

function decide(allowed: boolean) {
  const decision = { version, at: Date.now(), allowed };
  if (!allowed) tracker?.stop();
  try {
    localStorage.setItem(key, JSON.stringify(decision));
    storageFailed = false;
  } catch {
    // No persistent choice, no analytics. Denial remains effective in this tab.
    try {
      localStorage.removeItem(key);
    } catch {
      /* unavailable */
    }
    storageFailed = true;
    decision.allowed = false;
  }
  useConsent.setState({ decision, open: false });
}

export default function Analytics() {
  const route = useUiStore((s) => s.route);
  const { decision, open } = useConsent();
  const panel = useRef<HTMLElement>(null);
  const legal = route.name === 'privacy' || route.name === 'analytics-consent';

  useEffect(() => {
    if (!tracker) return;
    let timer: ReturnType<typeof setTimeout>;
    function sync() {
      clearTimeout(timer);
      if (storageFailed) return;
      const next = readChoice();
      if (!next?.allowed) tracker?.stop();
      const old = useConsent.getState().decision;
      if (next?.at !== old?.at || next?.allowed !== old?.allowed) useConsent.setState({ decision: next });
      if (next) timer = setTimeout(sync, Math.min(86400000, next.at + lifetime - Date.now() + 1));
    }
    function changed(event: StorageEvent) {
      if (!event.key || event.key === key) sync();
    }
    sync();
    window.addEventListener('storage', changed);
    window.addEventListener('pageshow', sync);
    window.addEventListener('focus', sync);
    return () => {
      clearTimeout(timer);
      window.removeEventListener('storage', changed);
      window.removeEventListener('pageshow', sync);
      window.removeEventListener('focus', sync);
    };
  }, [decision]);
  useEffect(() => {
    tracker?.visit(route);
  }, [decision, route]);
  useEffect(() => {
    if (open) panel.current?.focus();
  }, [open]);

  if (!configured || (!open && (decision || legal))) return null;
  return (
    <aside ref={panel} className="consent-panel" aria-label={tr('Cookies и аналитика')} tabIndex={-1}>
      <div>
        <strong>{tr('Cookies и аналитика')}</strong>
        <p>
          {tr(
            'Настройки и модели хранятся в браузере. С вашего согласия считаем анонимные просмотры без cookies.'
          )}
        </p>
        <span className="consent-panel-links">
          <a href="/privacy" target="_blank" rel="noopener noreferrer">
            {tr('Политика обработки данных')}
          </a>
          {' · '}
          <a href="/analytics-consent" target="_blank" rel="noopener noreferrer">
            {tr('Согласие на аналитику')}
          </a>
        </span>
      </div>
      <div className="choice-actions">
        <button
          type="button"
          className={decision?.allowed ? 'btn' : 'btn btn-primary'}
          onClick={() => (decision?.allowed ? useConsent.setState({ open: false }) : decide(true))}
        >
          {decision?.allowed ? tr('Оставить включённой') : tr('Согласиться')}
        </button>
        <button type="button" className="btn" onClick={() => decide(false)}>
          {decision?.allowed ? tr('Отозвать согласие') : tr('Отклонить')}
        </button>
      </div>
    </aside>
  );
}
