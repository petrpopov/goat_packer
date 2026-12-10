import type { ReactNode } from 'react';
import { serverMode } from '@/api/http';
import BrandMark from '@/components/BrandMark';
import Icon from '@/components/Icon';
import { useLinkHandler } from '@/hooks/useLinkHandler';
import { loginDestination, loginLink } from '@/utils/routes';
import { useUiStore } from '@/store/useUiStore';

export function PortalLink({ href, children, className }: { href: string; children: ReactNode; className?: string }) {
  return (
    <a href={href} onClick={useLinkHandler()} className={className}>
      {children}
    </a>
  );
}
export function EntryLink({ member, small = false }: { member: boolean; small?: boolean }) {
  const atLogin = useUiStore((state) => state.route.name === 'login');
  const next = atLogin ? loginDestination(location.search, location.hash) : '/cabinet';
  const ready = member || !serverMode;
  return (
    <PortalLink
      className={`btn ${small ? 'portal-entry' : 'btn-primary portal-primary'}`}
      href={ready ? '/cabinet' : loginLink(small ? 'signin' : 'register', next)}
    >
      {ready ? (serverMode ? 'В кабинет' : 'Открыть инструменты') : small ? 'Войти' : 'Создать аккаунт'}
      <Icon name="arrow-right" />
    </PortalLink>
  );
}
export default function PortalFrame({ member, children }: { member: boolean; children: ReactNode }) {
  const theme = useUiStore((s) => s.theme),
    toggle = useUiStore((s) => s.toggleTheme);
  return (
    <div className="portal">
      <a className="skip-link" href="#portal-main">
        К содержанию
      </a>
      <header className="portal-head">
        <div className="portal-wrap masthead">
          <PortalLink href="/" className="brand">
            <BrandMark size={30} />
            Goat Packer
          </PortalLink>
          <nav aria-label="На главной">
            <PortalLink href="/#tools">Инструменты</PortalLink>
            <PortalLink href="/#news">Новости</PortalLink>
            <PortalLink href="/#faq">Вопросы</PortalLink>
          </nav>
          <div className="portal-actions">
            <button className="icon-btn" type="button" aria-label="Переключить тему" onClick={toggle}>
              <Icon name={theme === 'dark' ? 'sun' : 'moon'} size={18} />
            </button>
            <EntryLink member={member} small />
          </div>
        </div>
      </header>
      <main id="portal-main" className="portal-wrap">
        {children}
      </main>
      <footer className="portal-footer">
        <div className="portal-wrap foot-grid">
          <div>
            <PortalLink href="/" className="brand">
              <BrandMark />
              Goat Packer
            </PortalLink>
            <p>Инструменты для серийной FDM-печати</p>
          </div>
          <nav aria-label="Инструменты">
            <b>Инструменты</b>
            <PortalLink href="/pack">Упаковка стола</PortalLink>
            <PortalLink href="/schedule">Расписание печати</PortalLink>
          </nav>
          <nav aria-label="О портале">
            <b>Портал</b>
            <PortalLink href="/#news">Новости</PortalLink>
            <PortalLink href="/#faq">Частые вопросы</PortalLink>
            <PortalLink href="/cabinet">Личный кабинет</PortalLink>
          </nav>
        </div>
      </footer>
    </div>
  );
}
