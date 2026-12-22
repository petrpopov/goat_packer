import { useCallback, useEffect, useRef, useState } from 'react';
import { useMutation } from '@tanstack/react-query';
import type { Submission, SubmissionState } from '@/api/submission';
import type { StartJobResponse } from '@/api/types';
import { tr } from '@/i18n';
import { pushToast } from '@/store/useToastStore';
import { apiErrorMessage } from '@/utils/jobs';

function describe(state: SubmissionState) {
  switch (state.kind) {
    case 'reserving': return tr('Запрашиваем место для загрузки…');
    case 'waiting': return tr('Очередь загрузки · место {0}. Не закрывайте вкладку.', state.position);
    case 'uploading': return state.percent < 100
      ? tr('Загрузка файла · {0}%', state.percent)
      : tr('Проверяем файл…');
    case 'busy': return tr('Ждём места в очереди расчётов. Не закрывайте вкладку.');
    case 'creating': return tr('Ставим задачу в очередь…');
  }
}

export function useJobSubmission(
  start: (form: FormData, flow: Submission) => Promise<StartJobResponse>,
  success: (result: StartJobResponse, form: FormData) => void
) {
  const active = useRef<AbortController | null>(null);
  const [stage, setStage] = useState<SubmissionState | null>(null);
  const cancel = useCallback(() => active.current?.abort(), []);
  useEffect(() => cancel, [cancel]);
  const mutation = useMutation({
    mutationFn: async (form: FormData) => {
      const controller = new AbortController();
      active.current = controller;
      return start(form, { signal: controller.signal, update: setStage });
    },
    onSuccess: success,
    onError: (error) => {
      if (error.name !== 'AbortError') pushToast(apiErrorMessage(error, tr('Не удалось выполнить запрос')), 'error');
    },
    onSettled: () => {
      active.current = null;
      setStage(null);
    },
  });
  const pending = stage && mutation.isPending ? {
    text: describe(stage),
    percent: stage.kind === 'uploading' ? stage.percent : null,
    cancel,
  } : null;
  return { ...mutation, pending, cancel };
}

export type PendingSubmission = ReturnType<typeof useJobSubmission>['pending'];
