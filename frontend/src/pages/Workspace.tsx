import { tr } from '@/i18n';
import { lazy, Suspense, useEffect, useState, type ReactNode } from 'react';
import { serverMode, standalone } from '@/api/http';
import type { Session } from '@/api/types';
import Shell from '@/components/Shell';
import { useUiStore } from '@/store/useUiStore';
import LocalJobsTable from './LocalJobsTable';
import { PortalLink } from './portal/PortalFrame';
import CabinetPage from './portal/CabinetPage';

const PackPage = lazy(() => import('./pack/PackPage'));
const SchedulePage = lazy(() => import('./schedule/SchedulePage'));
const HistoryPage = lazy(() => import('./HistoryPage'));
const AdminPage = lazy(() => import('./admin/AdminPage'));

/** Не стартуем рабочие запросы до открытия инструмента. При переходе между вкладками кабинета
 * оставляем уже открытую форму смонтированной: черновик, расчёт и передача в расписание живут дальше. */
function ToolSlot({ active, children }: { active: boolean; children: ReactNode }) {
  const [visited, setVisited] = useState(active);
  useEffect(() => {
    if (active) setVisited(true);
  }, [active]);
  return visited || active ? <div hidden={!active}>{children}</div> : null;
}
export default function Workspace({ user }: { user?: Session }) {
  const route = useUiStore((s) => s.route),
    navigate = useUiStore((s) => s.navigate),
    setCalibOpen = useUiStore((s) => s.setCalibOpen);
  useEffect(() => {
    if (standalone && (route.name === 'calibration' || route.name === 'job')) {
      navigate(route.name === 'job' ? '/jobs' : '/schedule', { replace: true });
      return;
    }
    if (route.name === 'calibration') {
      setCalibOpen(true);
      navigate('/pack', { replace: true });
    }
    if (
      (route.name === 'admin' && user?.role !== 'ADMIN') ||
      (!standalone && !serverMode && (route.name === 'job' || route.name === 'jobs'))
    )
      navigate('/cabinet', { replace: true });
  }, [route.name, user?.role, navigate, setCalibOpen]);
  return (
    <Shell user={user}>
      <Suspense
        fallback={
          <p className="page" role="status">
            {tr('Загрузка…')}
          </p>
        }
      >
        {route.name === 'cabinet' && <CabinetPage user={user} />}
        <ToolSlot active={route.name === 'pack'}>
          <PackPage />
        </ToolSlot>
        <ToolSlot active={route.name === 'schedule'}>
          {standalone ? (
            <section className="cabinet">
              <p className="folio">Goat Packer · Server</p>
              <h1>{tr('Расписание печати')}</h1>
              <p>{tr('В Free упаковка работает в браузере. Для планирования партий, автоматической калибровки и пробной нарезки нужен сервер.')}</p>
              <p>{tr('Сервер уже можно развернуть самостоятельно. Платное облако пока не запущено.')}</p>
              <a className="link" href="https://github.com/petrpopov/goat_packer/tree/master/deploy">{tr('Как развернуть сервер')}</a>
            </section>
          ) : <SchedulePage />}
        </ToolSlot>
        {standalone && route.name === 'jobs' && (
          <section className="page">
            <h1>{tr('Мои задачи')}</h1>
            <p>{tr('Файлы и результаты хранятся в этом браузере. Очистка данных сайта удалит их.')}</p>
            <PortalLink className="link" href="/pack">{tr('Открыть упаковщик')}</PortalLink>
            <LocalJobsTable />
          </section>
        )}
        {serverMode && (route.name === 'jobs' || route.name === 'job') && <HistoryPage />}
        {route.name === 'admin' && user?.role === 'ADMIN' && <AdminPage />}
      </Suspense>
    </Shell>
  );
}
