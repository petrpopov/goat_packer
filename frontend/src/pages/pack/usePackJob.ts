import { useMemo } from 'react';
import { packProgress } from '@/utils/progress';
import { useMutation, useQuery } from '@tanstack/react-query';
import { ApiError } from '@/api/http';
import { deleteJob } from '@/api/services';
import type { JobArtifact, PackJobInfo } from '@/api/types';
import { useJobView } from '@/hooks/useJob';
import { pushToast } from '@/store/useToastStore';
import { useUiStore } from '@/store/useUiStore';
import { isPlateFile, visibleArtifacts } from '@/utils/artifacts';
import { isRunningStatus } from '@/utils/jobs';
import { jobInputOptions, jobWorkspace } from './jobWorkspace';

/** Открытая задача упаковки (адрес /pack/<id>): статус, её собственный вход и отмена. */
export function usePackJob(jobId: string | null) {
  const navigate = useUiStore((state) => state.navigate);
  const { query, job, gone, active } = useJobView(jobId);
  const input = useQuery(jobInputOptions(jobId, job?.kind === 'pack' ? job.originalName : undefined));

  const stage = useMemo(
    () => job?.stage && packProgress(job.stage, job.params?.autoOrient === true),
    [job?.stage, job?.params?.autoOrient]
  );
  const result: PackJobInfo | null = job?.pack ?? null;
  const deliverables: JobArtifact[] = job?.artifacts ?? [];
  /** Сколько объектов получилось; null — итога ещё нет. */
  const resultCount = job?.status === 'SUCCEEDED' && result ? result.objectCount : null;
  /**
   * Сколько объектов на столе — итог, а пока его нет, число последней раскладки пакера (layout-событие):
   * раскладка видна раньше, чем стол собран. preliminary — число ещё может измениться (следующий уровень
   * растра пакера, а у окна печати — его нарезки).
   */
  const objectCount = resultCount ?? job?.layout?.objects ?? null;
  const countPreliminary = resultCount == null && objectCount != null;

  const cancelMutation = useMutation({
    mutationFn: (id: string) => deleteJob(id),
    onSuccess: () => navigate('/pack'),
    onError: (error) => {
      if (error instanceof ApiError && error.status === 404) navigate('/pack');
      else pushToast(error.message, 'error');
    },
  });

  return {
    query,
    stage,
    job,
    gone,
    active,
    input,
    workspace: jobWorkspace(jobId, job, input.data),
    running: isRunningStatus(job?.status),
    result,
    resultCount,
    objectCount,
    countPreliminary,
    deliverables,
    plateFile: visibleArtifacts(deliverables).find(isPlateFile),
    cancelJob: cancelMutation,
  };
}

export type PackJob = ReturnType<typeof usePackJob>;
