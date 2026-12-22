import type { Route } from '../utils/routes';

export const key = 'goat-analytics-consent';
export const version = 1;
export const lifetime = 180 * 24 * 60 * 60 * 1000;
export type Decision = { version: number; at: number; allowed: boolean };

export function parseChoice(raw: string | null, now: number): Decision | null {
  try {
    const value = JSON.parse(raw ?? 'null');
    if (
      value?.version === version &&
      Number.isSafeInteger(value.at) &&
      value.at <= now &&
      now - value.at < lifetime &&
      typeof value.allowed === 'boolean'
    )
      return value;
  } catch {
    /* Corrupt or unsupported decisions never grant consent. */
  }
  return null;
}

export function readChoice(): Decision | null {
  try {
    return parseChoice(localStorage.getItem(key), Date.now());
  } catch {
    return null;
  }
}

// The only possible page dimensions. Never consume a URL, query, hash, title or job identifier.
export function pageFor(route: Route) {
  switch (route.name) {
    case 'home':
      return '/';
    case 'printers':
      return '/printers';
    case 'cabinet':
      return '/cabinet';
    case 'pack':
      return route.jobId ? '/pack/job' : '/pack';
    case 'jobs':
      return '/jobs';
    case 'schedule':
      return '/schedule';
    default:
      return null;
  }
}
export type Analytics = { host: string; website: string; endpoint: string };
export function createTracker(settings: Analytics, permitted: () => boolean, send = fetch) {
  let last: string | null = null;
  const pending = new Set<AbortController>();
  function stop() {
    last = null;
    for (const controller of pending) controller.abort();
    pending.clear();
  }
  function visit(route: Route) {
    if (!permitted()) {
      stop();
      return;
    }
    const url = pageFor(route);
    if (!url || last === url) {
      last = url;
      return;
    }
    last = url;
    const controller = new AbortController();
    pending.add(controller);
    // No remote script, background queue, persistent visitor ID or automatic leave event.
    void send(settings.endpoint, {
      method: 'POST',
      credentials: 'omit',
      referrerPolicy: 'no-referrer',
      redirect: 'error',
      signal: controller.signal,
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ type: 'event', payload: { website: settings.website, hostname: settings.host, url } }),
    })
      .catch(() => undefined)
      .finally(() => pending.delete(controller));
  }
  return { visit, stop };
}
