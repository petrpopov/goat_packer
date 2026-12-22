import { tr } from '@/i18n';
import type { JobStatus } from '@/api/types';

const LABELS: Record<JobStatus, string> = {
  get QUEUED() { return tr('В очереди'); },
  get RUNNING() { return tr('Выполняется'); },
  get SUCCEEDED() { return tr('Готово'); },
  get FAILED() { return tr('Ошибка'); },
  get FINALIZING() { return tr('Сохранение'); },
  get LOST() { return tr('Нет связи'); },
  get RETRY_WAIT() { return tr('Ожидание повтора'); },
  get CANCELLED() { return tr('Отменено'); },
  get EXPIRED() { return tr('Истекло'); },
};

const PILL_CLASSES: Record<JobStatus, string> = {
  QUEUED: 'pill pill-muted',
  // Оранжевый — ход машины (DESIGN.md): идущая задача не должна выглядеть как «Готово» (зелёный).
  RUNNING: 'pill pill-run',
  SUCCEEDED: 'pill pill-ok',
  FAILED: 'pill pill-crit',
  FINALIZING: 'pill pill-run',
  LOST: 'pill pill-warn',
  RETRY_WAIT: 'pill pill-warn',
  CANCELLED: 'pill pill-muted',
  EXPIRED: 'pill pill-muted',
};

export default function StatusPill({ status }: { status: JobStatus }) {
  return <span className={PILL_CLASSES[status]}>{LABELS[status]}</span>;
}
