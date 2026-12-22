import { tr } from '@/i18n';
import { useMutation, useQuery } from '@tanstack/react-query';
import { deleteLocalJob, listLocalJobs } from '@/compute/localStore';
import Icon from '@/components/Icon';
import StatusPill from '@/components/StatusPill';
import { LIST_POLL_MS } from '@/config';
import { useLinkHandler } from '@/hooks/useLinkHandler';
import { pushToast } from '@/store/useToastStore';
import { useUiStore } from '@/store/useUiStore';
import { formatShortDateTime, objectsText } from '@/utils/format';

/**
 * «На этом компьютере»: задачи, посчитанные в браузере. Лежат только в IndexedDB этой вкладки
 * (браузера): ссылкой ими не поделиться, на сервере их нет.
 */
export default function LocalJobsTable() {
  const navigate = useUiStore((s) => s.navigate);
  const onLink = useLinkHandler();
  const list = useQuery({ queryKey: ['local-jobs'], queryFn: listLocalJobs, refetchInterval: LIST_POLL_MS });
  const remove = useMutation({
    mutationFn: deleteLocalJob,
    onSuccess: () => void list.refetch(),
    onError: (e) => pushToast(e.message, 'error'),
  });
  const items = list.data ?? [];
  if (items.length === 0) return null;

  return (
    <section className="page-section">
      <h2>
        {tr('На этом компьютере')} <span className="field-hint">{tr('— хранятся только в этом браузере, ссылкой не поделиться')}</span>
      </h2>
      <table className="table table-plain">
        <thead>
          <tr>
            <th>{tr('Файл')}</th>
            <th>{tr('Статус')}</th>
            <th>{tr('Создана')}</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {items.map((job) => {
            const href = (job.kind === 'schedule' ? '/schedule/' : '/pack/') + job.jobId;
            return (
              <tr
                key={job.jobId}
                className="row-link"
                onClick={(event) => {
                  if (!(event.target as HTMLElement).closest('a, button')) navigate(href);
                }}
              >
                <td>
                  <a className="link" href={href} onClick={onLink}>
                    {job.originalName}
                  </a>
                  {job.kind==='schedule' && <div className="row-sub">{tr('Расписание печати')}</div>}
                  {job.pack ? <div className="row-sub">{objectsText(job.pack.objectCount)} {tr('на столе')}</div> : null}
                </td>
                <td>
                  <StatusPill status={job.status} />
                </td>
                <td className="mono">{formatShortDateTime(job.createdAt)}</td>
                <td className="row-actions">
                  {job.status !== 'RUNNING' && (
                    <button
                      className="icon-btn"
                      aria-label={tr('Удалить задачу')}
                      data-tip={tr('Удалить задачу из этого браузера')}
                      data-tip-align="end"
                      disabled={remove.isPending}
                      onClick={() => {
                        if (window.confirm(tr('Удалить задачу и её файлы из этого браузера?'))) remove.mutate(job.jobId);
                      }}
                    >
                      <Icon name="x" />
                    </button>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </section>
  );
}
