import { useState, type FormEvent } from 'react';
import { useMutation } from '@tanstack/react-query';
import { serverApi } from '@/api/http';
import { prepareCsrf } from '@/api/server';
import Icon from '@/components/Icon';
import { useLinkHandler } from '@/hooks/useLinkHandler';
import { useUiStore } from '@/store/useUiStore';
import { pushToast } from '@/store/useToastStore';
import { accountChanged, authRequest, PASSWORD_MAX, PASSWORD_MIN } from '@/utils/auth';
import { loginLink, type LoginStep } from '@/utils/routes';

export default function LoginPage({ step, next }: { step: LoginStep; next: string }) {
  const [login, setLogin] = useState(''),
    [password, setPassword] = useState(''),
    [token, setToken] = useState('');
  const [shown, setShown] = useState(false);
  const navigate = useUiStore((s) => s.navigate),
    onLink = useLinkHandler();
  const register = step === 'register',
    reset = step === 'code';
  const action = register ? 'Создать аккаунт' : reset ? 'Сохранить пароль' : 'Войти';
  const mutation = useMutation({
    mutationFn: async () => {
      const request = authRequest(step, { login, password, token });
      await prepareCsrf();
      await serverApi.post(request.path, request.body);
    },
    onSuccess: () => {
      if (reset) {
        pushToast('Пароль изменён. Войдите с новым паролем.', 'success');
        navigate(loginLink('signin', next), { replace: true });
      } else {
        // Start the owner's workspace with clean query, form and file caches.
        accountChanged();
        location.replace(next);
      }
    },
  });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!mutation.isPending) mutation.mutate();
  };
  const link = (to: LoginStep, text: string) => (
    <a className="link" href={loginLink(to, next)} onClick={onLink}>
      {text}
    </a>
  );
  return (
    <section className="auth portal-auth">
      <div className="auth-card">
        <p className="folio">
          <i />
          Goat Packer
        </p>
        <h1>{register ? 'Создать аккаунт' : reset ? 'Новый пароль' : 'Вход в кабинет'}</h1>
        <p className="auth-sub">
          {register
            ? 'Логин и пароль откроют упаковщик и расписание.'
            : reset
              ? 'Попросите у администратора одноразовый код и введите его здесь.'
              : next.startsWith('/schedule')
                ? 'Войдите, чтобы составить расписание печати.'
                : next.startsWith('/pack')
                  ? 'Войдите, чтобы открыть упаковщик.'
                  : 'Здесь ваши инструменты и задачи печати.'}
        </p>
        <form onSubmit={submit}>
          {reset ? (
            <div className="field">
              <label className="field-label" htmlFor="tk">
                Код администратора
              </label>
              <input
                id="tk"
                className="input mono"
                autoComplete="one-time-code"
                value={token}
                onChange={(e) => setToken(e.target.value)}
                required
              />
            </div>
          ) : (
            <div className="field">
              <label className="field-label" htmlFor="lg">
                Логин
              </label>
              <input
                id="lg"
                className="input"
                autoComplete="username"
                autoCapitalize="none"
                spellCheck={false}
                minLength={3}
                maxLength={120}
                value={login}
                onChange={(e) => setLogin(e.target.value)}
                required
              />
              {register && <span className="field-hint">От 3 символов. Можно использовать адрес электронной почты.</span>}
            </div>
          )}
          <div className="field">
            <span className="field-label label-row">
              <label htmlFor="pw">{reset ? 'Новый пароль' : 'Пароль'}</label>
              {step === 'signin' && link('code', 'Забыли пароль?')}
            </span>
            <div className="input-suffix">
              <input
                id="pw"
                className="input"
                type={shown ? 'text' : 'password'}
                autoComplete={step === 'signin' ? 'current-password' : 'new-password'}
                minLength={step !== 'signin' ? PASSWORD_MIN : undefined}
                maxLength={PASSWORD_MAX}
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                required
              />
              <button
                type="button"
                className="icon-btn"
                aria-label={shown ? 'Скрыть пароль' : 'Показать пароль'}
                onClick={() => setShown((v) => !v)}
              >
                <Icon name={shown ? 'eye-off' : 'eye'} />
              </button>
            </div>
            {step !== 'signin' && <span className="field-hint">Минимум {PASSWORD_MIN} символов</span>}
          </div>
          {mutation.isError && (
            <p role="alert" className="error-block">
              {mutation.error.message}
            </p>
          )}
          <button className="btn btn-primary btn-lg" disabled={mutation.isPending}>
            {mutation.isPending ? 'Подождите…' : action}
          </button>
        </form>
        <p className="auth-foot">
          {register ? (
            <>Уже есть аккаунт? {link('signin', 'Войти')}</>
          ) : reset ? (
            link('signin', 'Вернуться ко входу')
          ) : (
            <>Нет аккаунта? {link('register', 'Создать аккаунт')}</>
          )}
        </p>
      </div>
    </section>
  );
}
