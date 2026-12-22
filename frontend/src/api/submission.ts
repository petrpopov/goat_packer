import { tr } from '@/i18n';
import { ApiError, serverApi } from './http';
import type { StartJobResponse } from './types';

export type SubmissionState =
  | { kind: 'reserving' }
  | { kind: 'waiting'; position: number }
  | { kind: 'uploading'; percent: number }
  | { kind: 'busy' }
  | { kind: 'creating' };

export interface Submission {
  signal: AbortSignal;
  update: (state: SubmissionState) => void;
}

interface Ticket {
  fileId: string;
  state: 'WAITING' | 'UPLOADING';
  queuePosition?: number;
}

function delay(ms: number, signal?: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    signal?.throwIfAborted();
    const timer = setTimeout(() => {
      signal?.removeEventListener('abort', abort);
      resolve();
    }, ms);
    function abort() {
      clearTimeout(timer);
      reject(signal?.reason);
    }
    signal?.addEventListener('abort', abort, { once: true });
  });
}

export function cancelServerJob(id: string) {
  return serverApi.post<void>(`/jobs/${encodeURIComponent(id)}/cancel`);
}

export async function uploadFile(file: File, flow?: Submission): Promise<string> {
  const signal = flow?.signal;
  signal?.throwIfAborted();
  flow?.update({ kind: 'reserving' });
  // Let the reservation resolve even after Cancel, so we can release its ID.
  let ticket = await serverApi.post<Ticket>('/uploads', { name: file.name, sizeBytes: file.size });
  const path = `/uploads/${encodeURIComponent(ticket.fileId)}`;
  try {
    while (ticket.state === 'WAITING') {
      const position = ticket.queuePosition ?? 1;
      flow?.update({ kind: 'waiting', position });
      await delay(Math.min(5000, 1000 + position * 200), signal);
      ticket = await serverApi.post<Ticket>(path + '/claim', {}, signal);
    }
    signal?.throwIfAborted();
    flow?.update({ kind: 'uploading', percent: 0 });
    await serverApi.putFile(path + '/content', file, signal, (sent, total) => {
      flow?.update({ kind: 'uploading', percent: Math.round(100 * sent / Math.max(1, total)) });
    });
    signal?.throwIfAborted();
    return ticket.fileId;
  } catch (error) {
    await serverApi.delete(path).catch(() => undefined);
    // Deleting a pending upload in My jobs also cancels the originating tab.
    if (error instanceof ApiError && error.status === 404) {
      throw new ApiError(tr('Загрузка отменена или время ожидания истекло. Можно отправить файл заново.'), error.code, error.status);
    }
    throw error;
  }
}

export async function enqueueJob(body: Record<string, unknown>, key: string, flow?: Submission) {
  const signal = flow?.signal;
  flow?.update({ kind: 'creating' });
  for (;;) {
    signal?.throwIfAborted();
    let result: StartJobResponse & { readToken?: string };
    try {
      // Don't abort this short POST: cancellation can race a committed job.
      result = await serverApi.createJob(body, key);
    } catch (error) {
      // Retry only transient saturation, never a user quota or a validation error.
      if (!(error instanceof ApiError && error.code === 'QUEUE_BUSY')) throw error;
      flow?.update({ kind: 'busy' });
      await delay(2500, signal);
      continue;
    }
    if (signal?.aborted) {
      await cancelServerJob(result.jobId);
      signal.throwIfAborted();
    }
    return result;
  }
}
