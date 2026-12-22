import { tr } from '@/i18n';
import { useEffect, useRef, useState } from 'react';
import type { MouseEvent } from 'react';
import { logout as endSession } from '@/api/server';
import Icon from '@/components/Icon';
import { useLinkHandler } from '@/hooks/useLinkHandler';
import type { Session } from '@/api/types';
import { accountChanged } from '@/utils/auth';
import { pushToast } from '@/store/useToastStore';

/** «petr» → «PE», «petr.popov» → «PP». */
export function initialsOf(login: string): string {
  const words = login
    .trim()
    .split(/[\s._-]+/)
    .filter(Boolean);
  return (words.length >= 2 ? words[0][0] + words[1][0] : login.slice(0, 2)).toUpperCase();
}

export default function AccountMenu({ user }: { user: Session }) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const onLink = useLinkHandler();

  useEffect(() => {
    if (!open) return;
    const onPointer = (e: PointerEvent) => {
      if (!wrapRef.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setOpen(false);
        triggerRef.current?.focus();
      }
    };
    document.addEventListener('pointerdown', onPointer);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('pointerdown', onPointer);
      document.removeEventListener('keydown', onKey);
    };
  }, [open]);

  const go = (event: MouseEvent<HTMLAnchorElement>) => {
    setOpen(false);
    onLink(event);
  };
  const logout = async () => {
    setOpen(false);
    try {
      await endSession();
      // Новый пользователь не должен увидеть кэш запросов и модель предыдущего.
      accountChanged();
      location.replace('/');
    } catch (e) {
      pushToast(e instanceof Error ? e.message : tr('Не удалось выйти'), 'error');
    }
  };

  return (
    <div className="menu-wrap" ref={wrapRef}>
      <button
        ref={triggerRef}
        type="button"
        className="avatar"
        aria-expanded={open}
        aria-label={tr('Аккаунт: {0}', user.login ?? '')}
        data-tip={user.login ?? ''}
        data-tip-align="end"
        onClick={() => setOpen((v) => !v)}
      >
        {initialsOf(user.login ?? '?')}
      </button>
      {open && (
        // Простое раскрытие со ссылками и кнопкой: role="menu" обязывал бы к стрелочной навигации.
        <div className="menu">
          <div className="menu-head">
            <b>{user.login}</b>
            <span>{user.role === 'ADMIN' ? tr('администратор') : tr('аккаунт')}</span>
          </div>
          <a className="menu-item" href="/jobs" onClick={go}>
            <Icon name="list" />
            {tr('Мои задачи')}
          </a>
          {user.role === 'ADMIN' && (
            <a className="menu-item" href="/admin" onClick={go}>
              <Icon name="shield" />
              {tr('Администрирование')}
            </a>
          )}
          <div className="menu-sep" aria-hidden="true" />
          <button type="button" className="menu-item" onClick={() => void logout()}>
            <Icon name="logout" />
            {tr('Выйти')}
          </button>
        </div>
      )}
    </div>
  );
}
