import type { LoginStep } from './routes';

/** Бэкенд требует пароль от 12 символов, не больше 72 байт UTF-8. */
export const PASSWORD_MIN = 12;
export const PASSWORD_MAX = 72;

export interface AuthFields {
  login?: string;
  password?: string;
  token?: string;
}

export function authRequest(step: LoginStep, fields: AuthFields): { path: string; body: Record<string, string> } {
  const password = fields.password ?? '';
  switch (step) {
    case 'signin':
      return { path: '/auth/login', body: { login: (fields.login ?? '').trim(), password } };
    case 'register':
      return { path: '/auth/register', body: { login: (fields.login ?? '').trim(), password } };
    case 'code':
      return { path: '/auth/reset', body: { token: (fields.token ?? '').trim(), password } };
  }
}

/** Очистить ключи общих ссылок этой вкладки и уведомить соседние о смене пользователя. */
export const ACCOUNT_CHANGE = 'goat.accountChanged';
export function accountChanged() {
  // Private mode may deny writes. A successful login/logout must still finish in this tab.
  try {
    for (const key of Object.keys(sessionStorage)) if (key.startsWith('access:')) sessionStorage.removeItem(key);
    localStorage.setItem(ACCOUNT_CHANGE, String(Date.now()));
  } catch {
    /* session is checked on focus */
  }
}
