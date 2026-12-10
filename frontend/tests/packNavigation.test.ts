import { afterEach, expect, test } from 'bun:test';
import { QueryClient, QueryObserver } from '@tanstack/react-query';
import { localParamsView } from '../src/compute/localJobs';
import { jobInputOptions, jobWorkspace, rememberJobInput } from '../src/pages/pack/jobWorkspace';
import { customPrinterProfile } from '../src/utils/printers';

const originalFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = originalFetch;
});

function submission(content: string, width: number, clearance: string) {
  const file = new File([content], 'piece.3mf'); // Имя может совпадать у разных моделей.
  const form = new FormData();
  form.set('file', file);
  form.set('clearance', clearance);
  const customBed = { width, depth: 200, height: 200, margin: 4 };
  const job = { profile: customPrinterProfile(customBed), params: { ...localParamsView(form), customBed } };
  return { file, form, job };
}

test('Back/Forward reopens the submitted job, not an empty draft or another job with the same filename', async () => {
  const client = new QueryClient();
  const observer = new QueryObserver(client, jobInputOptions(null));
  const stop = observer.subscribe(() => {});
  let downloads = 0;
  globalThis.fetch = (async () => {
    downloads++;
    return new Response(null, { status: 404 });
  }) as typeof fetch;
  try {
    const first = submission('first mesh', 210, '1.2');
    const second = submission('other mesh', 310, '2');
    const visit = (id: string | null, entry?: typeof first) => {
      observer.setOptions(jobInputOptions(id, entry?.file.name));
      return jobWorkspace(id, entry?.job ?? null, observer.getCurrentResult().data);
    };
    rememberJobInput(client, 'a', first.form);
    const firstInput = visit('a', first)?.file;
    expect(await firstInput?.text()).toBe('first mesh');
    expect(visit(null)).toBeNull(); // «Упаковка» очистила форму, наблюдатель остался смонтирован.
    expect(visit('a', first)?.file).toBe(firstInput); // Назад
    expect(visit(null)).toBeNull(); // Вперёд, новый файл и другой принтер
    rememberJobInput(client, 'b', second.form);
    expect(await visit('b', second)?.file?.text()).toBe('other mesh');
    const restored = visit('a', first);
    expect(restored?.file).toBe(firstInput);
    expect(restored?.profile).toBe(first.job.profile);
    expect(restored?.values.bed.width).toBe('210');
    expect(restored?.values.clearance).toBe('1.2');
    expect(visit('b', second)?.values.bed.width).toBe('310');
    const pending = visit('cold'); // Пока статус не пришёл, не показывать ни предыдущую задачу, ни черновик.
    expect(pending).not.toBeNull();
    expect(pending?.file).toBeNull();
    expect(pending?.profile).toBeNull();
    expect(downloads).toBe(0);
  } finally {
    stop();
    client.clear();
  }
});

test('returning after cache eviction loads only the addressed input and reuses it on the next visit', async () => {
  const client = new QueryClient();
  const entry = submission('source', 220, '1');
  const options = jobInputOptions('gone-from-cache', entry.file.name);
  const requests: string[] = [];
  globalThis.fetch = (async (url) => {
    requests.push(String(url));
    return new Response(entry.file);
  }) as typeof fetch;
  try {
    rememberJobInput(client, 'gone-from-cache', entry.form);
    client.removeQueries({ queryKey: options.queryKey });
    const loaded = await client.fetchQuery(options);
    expect(loaded.name).toBe(entry.file.name);
    expect(await loaded.text()).toBe('source');
    expect(await client.fetchQuery(options)).toBe(loaded);
    expect(requests).toEqual(['/api/jobs/gone-from-cache/input']);
  } finally {
    client.clear();
  }
});
