import { describe, expect, test } from 'bun:test';
import { parseRoute, routePath, loginDestination, loginLink } from '../src/utils/routes';

describe('parseRoute', () => {
  test('root is the public site; unknown URLs do not open tools', () => {
    expect(parseRoute('/')).toEqual({ name: 'home' });
    expect(parseRoute('/nope/x')).toEqual({ name: 'notfound' });
  });
  test('sections', () => {
    expect(parseRoute('/pack')).toEqual({ name: 'pack' });
    expect(parseRoute('/schedule')).toEqual({ name: 'schedule' });
    expect(parseRoute('/calibration')).toEqual({ name: 'calibration' });
    expect(parseRoute('/jobs')).toEqual({ name: 'jobs' });
    expect(parseRoute('/admin')).toEqual({ name: 'admin' });
  });
  test('job detail keeps the share-link shape /jobs/:id', () => {
    expect(parseRoute('/jobs/7f3a9c-01')).toEqual({ name: 'job', id: '7f3a9c-01' });
    expect(parseRoute('/jobs/7f3a9c-01/')).toEqual({ name: 'job', id: '7f3a9c-01' });
  });
  test('a pack job opens the packing workspace /pack/:id', () => {
    expect(parseRoute('/pack/03bc69b1-a474')).toEqual({ name: 'pack', jobId: '03bc69b1-a474' });
    expect(parseRoute('/pack/Bad Id')).toEqual({ name: 'pack' });
  });
  test('login steps', () => {
    expect(parseRoute('/login')).toEqual({ name: 'login', step: 'signin' });
    expect(parseRoute('/login/register')).toEqual({ name: 'login', step: 'register' });
    expect(parseRoute('/login/forgot')).toEqual({ name: 'login', step: 'code' });
    expect(parseRoute('/login/sent')).toEqual({ name: 'login', step: 'code' });
    expect(parseRoute('/login/code')).toEqual({ name: 'login', step: 'code' });
    expect(parseRoute('/login/other')).toEqual({ name: 'login', step: 'signin' });
  });
});

describe('routePath', () => {
  test('round-trips', () => {
    for (const path of [
      '/',
      '/cabinet',
      '/pack',
      '/pack/abc',
      '/schedule',
      '/calibration',
      '/jobs',
      '/jobs/abc',
      '/admin',
      '/login',
      '/login/code',
    ]) {
      expect(routePath(parseRoute(path))).toBe(path);
    }
  });
});

test('deep links survive sign-in and registration; share secrets stay in the fragment', () => {
  const target = '/pack/abc?debug=true#access=123abc';
  for (const step of ['signin', 'register', 'code'] as const) {
    const url = new URL(loginLink(step, target), 'https://test.invalid');
    expect(url.search).not.toContain('access');
    expect(loginDestination(url.search, url.hash)).toBe(target);
  }
  expect(loginDestination('?next=%2Fschedule')).toBe('/schedule');
  for (const bad of [
    'https://other.invalid',
    '//other.invalid',
    '/login',
    '/abc',
    '/cabinet/../login',
    '/pack/abc/extra',
    '/pack%2Fabc',
  ]) {
    expect(loginDestination(`?next=${encodeURIComponent(bad)}`)).toBe('/cabinet');
  }
  expect(loginDestination('?next=/schedule', '#access=private')).toBe('/schedule');
});
