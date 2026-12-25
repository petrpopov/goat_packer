import { afterEach, expect, test } from 'bun:test';
import { QueryClient, QueryObserver } from '@tanstack/react-query';
import { renderToStaticMarkup } from 'react-dom/server';
import { setLanguage } from '../src/i18n';
import GoatPreview from '../src/pages/pack/GoatPreview';
import { packDraftSource, tagSampleOptions } from '../src/pages/pack/packSamples';
import { parseRoute } from '../src/utils/routes';

const originalFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = originalFetch;
  setLanguage('ru');
});

test('only Free pack drafts recognize the goat and the legacy supports link', () => {
  const draft = parseRoute('/pack');
  for (const sample of ['goat', 'supports']) {
    const search = '?sample=' + sample;
    expect(packDraftSource(draft, search, true).sample).toBe('goat');
    expect(packDraftSource(draft, search, false).sample).toBeNull();
  }
  expect(packDraftSource(parseRoute('/ru/pack'), '?sample=tag&printer=u1', true)).toEqual({
    sample: 'tag',
    printer: 'u1',
  });
  expect(packDraftSource(draft, '?sample=tag', false).sample).toBeNull();
  expect(packDraftSource(draft, '?printer=u1', true)).toEqual({ sample: null, printer: 'u1' });
  for (const path of ['/pack/local-1', '/schedule', '/jobs']) {
    expect(packDraftSource(parseRoute(path), '?sample=tag&printer=u1', true)).toEqual({ sample: null, printer: null });
  }
});

test('ordinary drafts never select a sample, even with a printer preset', () => {
  for (const path of ['/pack', '/ru/pack']) {
    for (const query of ['', '?printer=u1', '?sample=', '?sample=unknown']) {
      expect(packDraftSource(parseRoute(path), query, true).sample).toBeNull();
    }
  }
});

test('the dedicated goat preview links to the tag without offering goat export', () => {
  setLanguage('ru');
  const preset = renderToStaticMarkup(<GoatPreview printer="u1" onFileChange={() => {}} />);
  expect(preset.match(/sample=tag&amp;printer=u1/g)).toHaveLength(1);
  const preview = renderToStaticMarkup(<GoatPreview onFileChange={() => {}} />);
  expect(preview).toContain('href="/pack?sample=tag"');
  expect(preview).toContain('accept=".3mf,.stl"');
  expect(preview).toContain('Для экспорта 3MF выберите брелок или свой файл.');
  expect(preview).not.toMatch(/<form|type="submit"|href="[^"]+\.3mf"/);
});

test('the tag loads once; a late response is invisible to new drafts and previews', async () => {
  const calls: string[] = [];
  let resolve!: (response: Response) => void;
  globalThis.fetch = ((url) => {
    calls.push(String(url));
    return new Promise<Response>((done) => {
      resolve = done;
    });
  }) as typeof fetch;

  const client = new QueryClient();
  const observer = new QueryObserver(client, tagSampleOptions('goat'));
  const stop = observer.subscribe(() => {});
  try {
    expect(calls).toEqual([]);
    observer.setOptions(tagSampleOptions('tag'));
    const pending = client.fetchQuery(tagSampleOptions('tag'));
    observer.setOptions(tagSampleOptions(null));
    resolve(new Response('test file'));
    const file = await pending;
    expect(file.name).toBe('goat-tag.3mf');
    expect(await file.text()).toBe('test file');
    expect(observer.getCurrentResult().data).toBeUndefined();
    observer.setOptions(tagSampleOptions('goat'));
    expect(observer.getCurrentResult().data).toBeUndefined();
    observer.setOptions(tagSampleOptions('tag'));
    expect(observer.getCurrentResult().data).toBe(file);
    expect(calls).toEqual(['/free/goat-tag.3mf']);
  } finally {
    stop();
    client.clear();
  }
});

test('an HTML fallback is not a downloadable sample even on HTTP 200', async () => {
  globalThis.fetch = (async () =>
    new Response('<html></html>', { headers: { 'Content-Type': 'text/html; charset=utf-8' } })) as typeof fetch;
  const client = new QueryClient();
  try {
    await expect(client.fetchQuery(tagSampleOptions('tag'))).rejects.toThrow('Sample unavailable');
  } finally {
    client.clear();
  }
});
