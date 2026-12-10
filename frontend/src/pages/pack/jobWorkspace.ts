import { queryOptions, skipToken, type QueryClient } from '@tanstack/react-query';
import { downloadJobInput } from '../../api/services';
import type { JobStatusResponse } from '../../api/types';
import { DEFAULT_PACK_FORM, valuesFromParams } from './packFormValues';

const inputKey = (jobId: string | null) => ['job-input', jobId] as const;

/** Один вход на задачу: после вытеснения из кэша он снова берётся с сервера или из IndexedDB. */
export const jobInputOptions = (jobId: string | null, name?: string) =>
  queryOptions({
    queryKey: inputKey(jobId),
    queryFn: jobId && name ? ({ signal }) => downloadJobInput(jobId, name, signal) : skipToken,
    staleTime: Infinity,
    retry: false,
  });

/** Файл именно отправленного запроса, даже если за время отправки черновик успели сменить. */
export function rememberJobInput(client: QueryClient, jobId: string, submitted: FormData) {
  const file = submitted.get('file');
  if (file instanceof File) client.setQueryData(inputKey(jobId), file);
}

/** Только /pack показывает черновик. У /pack/<id> свой стол даже пока статус или файл ещё в пути. */
export function jobWorkspace(
  jobId: string | null,
  job: Pick<JobStatusResponse, 'profile' | 'params'> | null,
  input?: File
) {
  if (jobId === null) return null;
  return {
    file: input ?? null,
    profile: job?.profile ?? null,
    custom: job?.params?.customBed != null,
    values: job?.params ? valuesFromParams(job.params, DEFAULT_PACK_FORM) : DEFAULT_PACK_FORM,
  };
}
