import { afterEach, expect, test } from 'bun:test';
import { enqueueJob, uploadFile, type SubmissionState } from '../src/api/submission';
import { serverApi } from '../src/api/http';

const oldFetch = globalThis.fetch;
const oldPut = serverApi.putFile;
afterEach(() => {
  globalThis.fetch = oldFetch;
  serverApi.putFile = oldPut;
});

const file = new File(['test'], 'part.3mf');
function requestLog(reply: (n: number) => Response) {
  const calls: string[] = [];
  globalThis.fetch = (async (url, init) => {
    calls.push(`${init?.method} ${url}`);
    return reply(calls.length);
  }) as typeof fetch;
  return calls;
}

test('cancel releases the ticket, without sending model bytes or a job', async () => {
  const controller = new AbortController();
  const states: SubmissionState[] = [];
  const calls = requestLog(() => Response.json({ fileId: 'ticket', state: 'WAITING', queuePosition: 4 }));
  const promise = uploadFile(file, { signal: controller.signal, update: (s) => {
    states.push(s);
    if (s.kind === 'waiting') setTimeout(() => controller.abort(), 1);
  } });
  await expect(promise).rejects.toMatchObject({ name: 'AbortError' });
  expect(states.at(-1)).toEqual({ kind: 'waiting', position: 4 });
  expect(calls).toEqual(['POST /api/v2/uploads', 'DELETE /api/v2/uploads/ticket']);
});

test('waits for the same reservation before uploading exactly once', async () => {
  const controller = new AbortController();
  const calls = requestLog((n) => Response.json({ fileId: 'ticket', state: n === 1 ? 'WAITING' : 'UPLOADING', queuePosition: 1 }));
  const states: SubmissionState[] = [];
  let sent = 0;
  serverApi.putFile = async <T>(path: string, body: File, signal?: AbortSignal) => {
    expect(path).toBe('/uploads/ticket/content');
    expect(body).toBe(file);
    expect(signal).toBe(controller.signal);
    sent++;
    return {} as T;
  };
  expect(await uploadFile(file, { signal: controller.signal, update: (s) => states.push(s) })).toBe('ticket');
  expect(calls).toEqual(['POST /api/v2/uploads', 'POST /api/v2/uploads/ticket/claim']);
  expect(states.map((s) => s.kind)).toEqual(['reserving', 'waiting', 'uploading']);
  expect(sent).toBe(1);
});

test('cancellation racing job creation stops the new job rather than deleting its result', async () => {
  const controller = new AbortController();
  const calls = requestLog(() => {
    controller.abort();
    return Response.json({ jobId: 'just-created' });
  });
  await expect(enqueueJob({}, 'request-key', { signal: controller.signal, update() {} }))
    .rejects.toMatchObject({ name: 'AbortError' });
  expect(calls).toEqual(['POST /api/v2/jobs', 'POST /api/v2/jobs/just-created/cancel']);
});

test('only transient saturation is retried and uses the same idempotency key', async () => {
  const keys: (string | null)[] = [];
  globalThis.fetch = (async (_, init) => {
    keys.push(new Headers(init?.headers).get('Idempotency-Key'));
    return keys.length === 1
      ? Response.json({ code: 'QUEUE_BUSY' }, { status: 429 })
      : Response.json({ jobId: 'admitted' });
  }) as typeof fetch;
  expect((await enqueueJob({}, 'request-key')).jobId).toBe('admitted');
  expect(keys).toEqual(['request-key', 'request-key']);
  const calls = requestLog(() => Response.json({ code: 'QUOTA_EXCEEDED' }, { status: 429 }));
  await expect(enqueueJob({}, 'request-key')).rejects.toMatchObject({ code: 'QUOTA_EXCEEDED' });
  expect(calls).toHaveLength(1);
});
