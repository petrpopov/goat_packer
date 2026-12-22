/** URL кабинета сохраняют старые ссылки на задачи, в том числе с ключом в #access. */
export type LoginStep = 'signin' | 'register' | 'code';
export type Route =
  | { name: 'home' | 'printers' | 'privacy' | 'analytics-consent' | 'notfound' | 'cabinet' | 'calibration' | 'jobs' | 'admin' }
  | { name: 'schedule'; jobId?: string }
  | { name: 'pack'; jobId?: string }
  | { name: 'job'; id: string }
  | { name: 'login'; step: LoginStep };

const JOB_ID = /^[a-z0-9-]+$/;
export function parseRoute(pathname: string): Route {
  const [head, tail, extra] = pathname.split('/').filter(Boolean);
  if (extra) return { name: 'notfound' };
  if (!tail && (head === 'printers' || head === 'privacy' || head === 'analytics-consent')) return { name: head };
  if (!head) return { name: 'home' };
  if (head === 'login') {
    // Старые адреса восстановления ведут к действующему способу — коду администратора.
    return {
      name: 'login',
      step: tail === 'register' ? 'register' : ['code', 'forgot', 'sent'].includes(tail) ? 'code' : 'signin',
    };
  }
  if (head === 'schedule' && tail?.startsWith('local-') && JOB_ID.test(tail)) return { name:'schedule',jobId:tail };
  if (head === 'pack') return tail && JOB_ID.test(tail) ? { name: 'pack', jobId: tail } : { name: 'pack' };
  if (head === 'jobs') return tail && JOB_ID.test(tail) ? { name: 'job', id: tail } : { name: 'jobs' };
  if (!tail && (head === 'cabinet' || head === 'schedule' || head === 'calibration' || head === 'admin'))
    return { name: head };
  return { name: 'notfound' };
}

export function routePath(route: Route): string {
  switch (route.name) {
    case 'home':
      return '/';
    case 'job':
      return `/jobs/${route.id}`;
    case 'schedule':
      return route.jobId ? '/schedule/' + route.jobId : '/schedule';
    case 'pack':
      return route.jobId ? `/pack/${route.jobId}` : '/pack';
    case 'login':
      return route.step === 'signin' ? '/login' : `/login/${route.step}`;
    default:
      return `/${route.name}`;
  }
}

// Только канонический путь инструмента. Не принимаем внешний адрес и никогда не вкладываем
// секрет #access в query: он не должен попасть в журнал HTTP даже на промежуточном экране входа.
export function loginDestination(search: string, hash = ''): string {
  const next = new URLSearchParams(search).get('next') ?? '/cabinet';
  const [path, query] = next.split('?');
  const route = parseRoute(path);
  if (['home', 'login', 'notfound', 'printers', 'privacy', 'analytics-consent'].includes(route.name) || routePath(route) !== path) return '/cabinet';
  const job = route.name === 'job' || (route.name === 'pack' && route.jobId);
  const access = job && /^#access=[a-zA-Z0-9_-]{1,128}$/.test(hash) ? hash : '';
  return path + (job && query === 'debug=true' ? '?debug=true' : '') + access;
}

export function loginLink(step: LoginStep, next: string): string {
  const [path, token] = next.split('#');
  return (
    routePath({ name: 'login', step }) +
    (path === '/cabinet' ? '' : `?next=${encodeURIComponent(path)}`) +
    (token ? `#${token}` : '')
  );
}
