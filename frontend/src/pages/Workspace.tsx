import { lazy, Suspense, useEffect, useState, type ReactNode } from 'react';
import { serverMode } from '@/api/http';
import type { Session } from '@/api/types';
import Shell from '@/components/Shell';
import { useUiStore } from '@/store/useUiStore';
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
    if (route.name === 'calibration') {
      setCalibOpen(true);
      navigate('/pack', { replace: true });
    }
    if (
      (route.name === 'admin' && user?.role !== 'ADMIN') ||
      (!serverMode && (route.name === 'job' || route.name === 'jobs'))
    )
      navigate('/cabinet', { replace: true });
  }, [route.name, user?.role, navigate, setCalibOpen]);
  return (
    <Shell user={user}>
      <Suspense
        fallback={
          <p className="page" role="status">
            Загрузка…
          </p>
        }
      >
        {route.name === 'cabinet' && <CabinetPage user={user} />}
        <ToolSlot active={route.name === 'pack'}>
          <PackPage />
        </ToolSlot>
        <ToolSlot active={route.name === 'schedule'}>
          <SchedulePage />
        </ToolSlot>
        {serverMode && (route.name === 'jobs' || route.name === 'job') && <HistoryPage />}
        {route.name === 'admin' && user?.role === 'ADMIN' && <AdminPage />}
      </Suspense>
    </Shell>
  );
}
