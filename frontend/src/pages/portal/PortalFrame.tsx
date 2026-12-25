import { configured, openConsent } from '@/privacy/Analytics';
import ProjectLinks from '@/components/ProjectLinks';
import LanguageSwitch from '@/components/LanguageSwitch';
import { tr } from '@/i18n';
import type { ReactNode } from 'react';
import { serverMode, standalone } from '@/api/http';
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
      href={standalone ? '/pack' : ready ? '/cabinet' : loginLink(small ? 'signin' : 'register', next)}
    >
      {standalone ? (small ? tr('Начать бесплатно') : tr('Открыть упаковщик')) : ready ? (serverMode ? tr('Рабочая область') : tr('Открыть инструменты')) : small ? tr('Войти') : tr('Создать аккаунт')}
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
        {tr('К содержанию')}
      </a>
      <header className="portal-head">
        <div className="portal-wrap masthead">
          <PortalLink href="/" className="brand">
            <BrandMark size={30} />
            Goat Packer
          </PortalLink>
          <nav aria-label={tr('На главной')}>
            <PortalLink href="/#tools">{tr('Инструменты')}</PortalLink>
            <PortalLink href="/printers">{tr('Принтеры')}</PortalLink>
            <PortalLink href="/#news">{tr('Новости')}</PortalLink>
            <PortalLink href="/#faq">{tr('Вопросы')}</PortalLink>
          </nav>
          <div className="portal-actions">
            <LanguageSwitch />
            <button className="icon-btn" type="button" aria-label={tr('Переключить тему')} onClick={toggle}>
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
            <p>{tr('Инструменты для серийной FDM-печати')}</p>
            <ProjectLinks notices />
          </div>
          <nav aria-label={tr('Инструменты')}>
            <b>{tr('Инструменты')}</b>
            <PortalLink href="/pack">{tr('Упаковка стола')}</PortalLink>
            <PortalLink href="/schedule">{tr('Расписание печати')}</PortalLink>
          </nav>
          <nav aria-label={tr('О портале')}>
            <b>{tr('Портал')}</b>
            <PortalLink href="/printers">{tr('Принтеры')}</PortalLink>
            <PortalLink href="/#news">{tr('Новости')}</PortalLink>
            <PortalLink href="/#faq">{tr('Частые вопросы')}</PortalLink>
            <PortalLink href={standalone ? '/pack' : '/cabinet'}>{standalone ? tr('Начать бесплатно') : tr('Рабочая область')}</PortalLink>
          </nav>
        </div>
        {configured && <nav className="portal-wrap privacy-links" aria-label={tr('Cookies и аналитика')}>
          <button type="button" onClick={openConsent}>{tr('Cookies и аналитика')}</button>
          <PortalLink href="/privacy">{tr('Политика обработки данных')}</PortalLink>
          <PortalLink href="/analytics-consent">{tr('Согласие на аналитику')}</PortalLink>
          <a href="mailto:info@goatpacker.top">info@goatpacker.top</a>
        </nav>}
      </footer>
    </div>
  );
}
