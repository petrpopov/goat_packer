import { tr } from '@/i18n';
import type { JobStatusResponse } from '@/api/types';
import type { ComputePlaceState } from './useComputePlace';

export function ThreadControls({ state, disabled }: { state: ComputePlaceState; disabled: boolean }) {
  const {
    hardware,
    request,
    selectThreads,
    plan: { execution, max, automatic, angleLimit },
  } = state;
  const manual = request !== null;
  const hint =
    hardware.cpus === 1
      ? tr('Доступен один поток.')
      : hardware.shared
        ? tr('Доступно потоков: {0}. Оставьте часть для других программ.', hardware.cpus)
        : tr(
            'В этом браузере одновременно проверяется до 2 углов (с автоподбором — до {0}).',
            angleLimit
          );
  return (
    <div className="field thread-controls">
      <div className="thread-select">
        <label className="field-label" htmlFor="pack-threads">
          {tr('Потоки процессора')}
        </label>
        <select
          className="input mono"
          id="pack-threads"
          aria-describedby="pack-thread-hint"
          value={manual ? String(execution.threads) : 'auto'}
          disabled={disabled || max === 1}
          onChange={(e) => selectThreads(e.target.value === 'auto' ? null : Number(e.target.value))}
        >
          <option value="auto">{tr('Авто · {0}', automatic)}</option>
          {Array.from({ length: max }, (_, i) => (
            <option key={i + 1} value={i + 1}>
              {i + 1}
            </option>
          ))}
        </select>
      </div>
      <span className="field-hint" id="pack-thread-hint">
        {hint}
      </span>
    </div>
  );
}

export function ThreadStatus({ job, details = false }: { job: JobStatusResponse; details?: boolean }) {
  const plan = job.execution;
  if (!plan) return null;
  const text =
    plan.mode === 'workers'
      ? job.activeWorkers != null
        ? tr('Активных потоков: {0} из {1}', job.activeWorkers, plan.threads)
        : tr('Лимит потоков: {0}', plan.threads)
      : tr('Потоков: {0}', plan.threads);
  return (
    <>
      <strong>{text}</strong>
      {details && (
        <span className="field-hint thread-mode">
          {plan.mode === 'shared'
            ? tr('Многопоточный расчёт в браузере')
            : plan.mode === 'workers'
              ? tr('Параллельный расчёт в браузере')
              : tr('Однопоточный расчёт')}
        </span>
      )}
    </>
  );
}
