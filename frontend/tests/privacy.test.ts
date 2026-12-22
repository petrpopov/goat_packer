import { test, expect } from 'bun:test';
import { parseChoice, lifetime, version, createTracker, pageFor } from '../src/privacy/consent';
import { parseRoute, routePath } from '../src/utils/routes';

test('consent is explicit and versioned, expires and fails closed', () => {
  const yes = { version, at: 12345, allowed: true };
  for (const raw of [
    null,
    '',
    '{',
    '{}',
    'true',
    JSON.stringify({ ...yes, version: 0 }),
    JSON.stringify({ ...yes, allowed: 'true' }),
  ]) {
    expect(parseChoice(raw, yes.at)).toBeNull();
  }
  expect(parseChoice(JSON.stringify(yes), yes.at - 1)).toBeNull();
  expect(parseChoice(JSON.stringify(yes), yes.at + lifetime)).toBeNull();
  expect(parseChoice(JSON.stringify(yes), yes.at + lifetime - 1)).toEqual(yes);
  expect(parseChoice(JSON.stringify({ ...yes, allowed: false }), yes.at)?.allowed).toBe(false);
});

test('analytics stops synchronously on withdrawal and never sends identifiers', () => {
  const calls: RequestInit[] = [];
  let granted = false;
  const tracker = createTracker(
    { host: 'example.test', website: 'site', endpoint: 'https://counter.test/api/send' },
    () => granted,
    (async (_: string, options: RequestInit) => {
      calls.push(options);
      return new Response();
    }) as typeof fetch
  );
  tracker.visit({ name: 'home' });
  tracker.visit({ name: 'pack' });
  expect(calls).toHaveLength(0);
  granted = true;
  tracker.visit({ name: 'pack', jobId: 'local-private-file-name' });
  tracker.visit({ name: 'pack', jobId: 'another-private-name' });
  expect(calls).toHaveLength(1);
  expect(JSON.parse(String(calls[0].body))).toEqual({
    type: 'event',
    payload: { website: 'site', hostname: 'example.test', url: '/pack/job' },
  });
  expect(calls[0].credentials).toBe('omit');
  expect(calls[0].referrerPolicy).toBe('no-referrer');
  granted = false;
  tracker.stop();
  expect(calls[0].signal?.aborted).toBe(true);
  tracker.visit({ name: 'schedule' });
  expect(calls).toHaveLength(1);
  granted = true;
  tracker.visit({ name: 'schedule' });
  expect(calls).toHaveLength(2);
});

test('legal pages are public, sensitive and unknown routes are never measured', () => {
  for (const path of ['/privacy', '/analytics-consent']) expect(routePath(parseRoute(path))).toBe(path);
  for (const path of ['/privacy', '/analytics-consent', '/login', '/admin', '/random', '/jobs/private-id']) {
    expect(pageFor(parseRoute(path))).toBeNull();
  }
});
