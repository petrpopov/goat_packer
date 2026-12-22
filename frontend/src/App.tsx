import Analytics, { configured } from '@/privacy/Analytics';
import { useStore } from 'zustand';
import { language, tr } from '@/i18n';
import { lazy, Suspense, useEffect, useState, type ReactNode } from 'react';
import { serverApi, serverMode } from '@/api/http';
import ToastHost from '@/components/ToastHost';
import { useSession } from '@/hooks/useSession';
import LoginPage from '@/pages/LoginPage';
import LandingPage from '@/pages/portal/LandingPage';
import PortalFrame, { PortalLink } from '@/pages/portal/PortalFrame';
import { useUiStore } from '@/store/useUiStore';
import { ACCOUNT_CHANGE } from '@/utils/auth';
import { loginDestination, loginLink } from '@/utils/routes';

// Neither the real scene, the printer catalog nor the benchmark belongs on the public landing page.
const PrintersPage = lazy(() => import('@/pages/portal/PrintersPage'));
const LegalPage = lazy(() => import('@/privacy/LegalPage'));
const Workspace = lazy(() => import('@/pages/Workspace'));
function Redirect({ to }: { to: string }) {
  const navigate = useUiStore((s) => s.navigate);
  useEffect(() => navigate(to, { replace: true }), [navigate, to]);
  return null;
}
function Notice({ text, retry }: { text: string; retry?: () => void }) {
  return (
    <section className="portal-notice" role="status">
      <p>{text}</p>
      {retry && (
        <button className="btn" onClick={retry}>
          {tr('Повторить')}
        </button>
      )}
    </section>
  );
}
/** Redeem only after authentication. Keep the token out of HTTP URLs and the query cache. */
function SharedJob({ id, token }: { id: string; token: string }) {
  const navigate = useUiStore((s) => s.navigate);
  const [failed, setFailed] = useState(false),
    [attempt, setAttempt] = useState(0);
  useEffect(() => {
    const ctrl = new AbortController();
    void serverApi
      .post('/access', { jobId: id, token }, ctrl.signal)
      .then(() => {
        if (!ctrl.signal.aborted) navigate(location.pathname + location.search, { replace: true });
      })
      .catch(() => {
        if (!ctrl.signal.aborted) setFailed(true);
      });
    return () => ctrl.abort();
  }, [id, token, attempt, navigate]);
  return failed ? (
    <Notice
      text={tr('Не удалось открыть задачу по этой ссылке. Попросите владельца прислать новую.')}
      retry={() => {
        setFailed(false);
        setAttempt((a) => a + 1);
      }}
    />
  ) : (
    <Notice text={tr('Открываем задачу…')} />
  );
}
function Application() {
  const route = useUiStore((s) => s.route);
  const session = useSession();
  const user = session.data ?? undefined;
  const id = route.name === 'pack' ? route.jobId : route.name === 'job' ? route.id : null;
  const access = id ? new URLSearchParams(location.hash.slice(1)).get('access') : null;
  useEffect(() => {
    if (!serverMode) return;
    const changed = (event: StorageEvent) => {
      if (event.key === ACCOUNT_CHANGE) location.reload();
    };
    const restored = (event: PageTransitionEvent) => {
      if (event.persisted) location.reload();
    };
    window.addEventListener('storage', changed);
    window.addEventListener('pageshow', restored);
    return () => {
      window.removeEventListener('storage', changed);
      window.removeEventListener('pageshow', restored);
    };
  }, []);
  const frame = (child: ReactNode) => <PortalFrame member={Boolean(user)}>{child}</PortalFrame>;
  if (route.name === 'home') return frame(<LandingPage member={Boolean(user)} />);
  if (route.name === 'printers') {
    return frame(<Suspense fallback={<Notice text={tr('Загрузка…')} />}><PrintersPage /></Suspense>);
  }
  if (route.name === 'privacy' || route.name === 'analytics-consent') {
    if (!configured) return <Redirect to="/" />;
    return frame(<Suspense fallback={<Notice text={tr('Загрузка…')} />}><LegalPage policy={route.name === 'privacy'} /></Suspense>);
  }
  if (route.name === 'notfound')
    return frame(
      <section className="portal-notice">
        <h1>{tr('Страница не найдена')}</h1>
        <PortalLink className="link" href="/">
          {tr('На главную')}
        </PortalLink>
      </section>
    );
  if (route.name === 'login') {
    const next = loginDestination(location.search, location.hash);
    if (!serverMode || user) return <Redirect to={next} />;
    return frame(<LoginPage key={route.step} step={route.step} next={next} />);
  }
  if (serverMode) {
    if (session.isError) return frame(<Notice text={session.error.message} retry={() => void session.refetch()} />);
    if (session.isPending) return frame(<Notice text={tr('Проверяем вход…')} />);
    if (!user) return <Redirect to={loginLink('signin', location.pathname + location.search + location.hash)} />;
    if (id && access) return frame(<SharedJob key={id} id={id} token={access} />);
  }
  return (
    <Suspense fallback={<Notice text={tr('Открываем рабочую область…')} />}>
      <Workspace user={user} />
    </Suspense>
  );
}
export default function App() {
  // Re-render the active workspace without remounting forms or interrupting local jobs.
  const current = useStore(language);
  useEffect(() => {
    document.documentElement.lang = current;
    document.title = current === 'en'
      ? 'Goat Packer — plate packing and print scheduling'
      : 'Goat Packer — упаковка стола и расписание печати';
    document.querySelector('meta[name="description"]')?.setAttribute('content', current === 'en'
      ? 'Fill your build plate with copies of one model and schedule print batches. Open an STL or 3MF in your browser.'
      : 'Заполните стол копиями одной модели и составьте расписание печати. Откройте STL или 3MF прямо в браузере.');
  }, [current]);
  return (
    <>
      <Application />
      {configured && <Analytics />}
      <ToastHost />
    </>
  );
}
