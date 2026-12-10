import { useQuery } from '@tanstack/react-query';
import { listJobs } from '@/api/server';
import type { Session } from '@/api/types';
import Icon from '@/components/Icon';
import StatusPill from '@/components/StatusPill';
import { formatShortDateTime } from '@/utils/format';
import { PortalLink } from './PortalFrame';
import ToolFigure from './ToolFigure';
import { tools } from './content';

function RecentJobs() {
  const history = useQuery({ queryKey: ['history', 0], queryFn: () => listJobs(0) });
  return (
    <section className="cabinet-recent">
      <div className="section-heading">
        <h2>Последние задачи на сервере</h2>
        <PortalLink className="quiet-link" href="/jobs">
          Мои задачи <Icon name="arrow-right" />
        </PortalLink>
      </div>
      {history.isPending ? (
        <p role="status">Загружаем задачи…</p>
      ) : history.isError ? (
        <p role="alert">
          {history.error.message}{' '}
          <button className="link" onClick={() => void history.refetch()}>
            Повторить
          </button>
        </p>
      ) : history.data.items.length === 0 ? (
        <p>Пока нет задач на сервере. Начните с упаковки или загрузите готовый стол в расписание.</p>
      ) : (
        <ul>
          {history.data.items.slice(0, 4).map((j) => (
            <li key={j.jobId}>
              <PortalLink href={`/${j.kind === 'pack' ? 'pack' : 'jobs'}/${j.jobId}`}>{j.originalName}</PortalLink>
              <StatusPill status={j.status} />
              <span className="mono">{formatShortDateTime(j.createdAt)}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
export default function CabinetPage({ user }: { user?: Session }) {
  return (
    <div className="cabinet">
      <p className="folio">
        <i />
        {user ? 'Аккаунт' : 'Локальная версия'}
        {user && <span className="mono">/ {user.login}</span>}
      </p>
      <h1>{user ? 'Личный кабинет' : 'Рабочий стол'}</h1>
      <div className="cabinet-tools">
        {tools.map((t) => (
          <PortalLink className="cabinet-tool" href={`/${t.id}`} key={t.id}>
            <ToolFigure kind={t.id} />
            <div>
              <h2>{t.title}</h2>
              <p>{t.id === 'pack' ? 'Из одной модели в готовый стол' : 'Из готового стола в план на сутки'}</p>
            </div>
            <Icon name="arrow-right" size={20} />
          </PortalLink>
        ))}
      </div>
      {user && <RecentJobs />}
    </div>
  );
}
