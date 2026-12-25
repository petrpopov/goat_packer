import { source } from '@/components/ProjectLinks';
import { configured, openConsent } from '@/privacy/Analytics';
import LanguageSwitch from '@/components/LanguageSwitch';
import { tr } from '@/i18n';
import type { ReactNode } from 'react';
import { serverMode, standalone } from '@/api/http';
import AccountMenu from '@/components/AccountMenu';
import BrandMark from '@/components/BrandMark';
import Icon, { type IconName } from '@/components/Icon';
import { useLinkHandler } from '@/hooks/useLinkHandler';
import type { Session } from '@/api/types';
import { useUiStore } from '@/store/useUiStore';
import type { Route } from '@/utils/routes';

interface NavItem {
  path: string;
  label: string;
  compact?: string;
  icon: IconName;
  match: Route['name'][];
}

const WORK_ITEMS: NavItem[] = [
  { path: '/cabinet', get label() { return tr('Рабочая область'); }, get compact() { return tr('Обзор'); }, icon: 'workspace', match: ['cabinet'] },
  // Открытая задача (/pack/<id>) — пункт «Мои задачи»: «Упаковка» всегда начинает новую.
  { path: '/pack', get label() { return tr('Упаковка'); }, get compact() { return tr('Раскладка'); }, icon: 'plate', match: ['pack'] },
  { path: '/schedule', get label() { return tr('Расписание'); }, icon: 'timeline', match: ['schedule'] },
];
const JOBS_ITEM: NavItem = { path: '/jobs', get label() { return tr('Мои задачи'); }, get compact() { return tr('Задачи'); }, icon: 'list', match: ['jobs', 'job'] };
const ADMIN_ITEM: NavItem = { path: '/admin', get label() { return tr('Администрирование'); }, get compact() { return tr('Админ'); }, icon: 'shield', match: ['admin'] };

export default function Shell({ user, children }: { user?: Session; children: ReactNode }) {
  const route = useUiStore((s) => s.route);
  const newDraft = useUiStore((s) => s.newDraft);
  const rail = useUiStore((s) => s.rail);
  const toggleRail = useUiStore((s) => s.toggleRail);
  const theme = useUiStore((s) => s.theme);
  const toggleTheme = useUiStore((s) => s.toggleTheme);
  const onLink = useLinkHandler();

  const navLink = (item: NavItem) => {
    const active = item.match.includes(route.name);
    return (
      <a
        key={item.path}
        href={item.path}
        onClick={
          item.path === '/pack'
            ? (event) => {
                if (event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0) return;
                event.preventDefault();
                newDraft();
              }
            : onLink
        }
        data-tip={item.label}
        data-tip-pos="right"
        className={`nav-item${active ? ' active' : ''}`}
        aria-current={active ? 'page' : undefined}
      >
        <Icon name={item.icon} />
        <span className="nav-label">{item.label}</span>
        {item.compact && <span className="nav-compact">{item.compact}</span>}
      </a>
    );
  };

  // Keep the four primary destinations visible on a phone, without horizontal scrolling.
  const utilities = (
    <div className="nav-utilities">
      {configured && (
        <button type="button" className="nav-item" onClick={openConsent}
          aria-label={tr('Cookies и аналитика')} data-tip={tr('Cookies и аналитика')} data-tip-pos="right">
          <Icon name="privacy" /><span className="nav-label">{tr('Cookies')}</span>
        </button>
      )}
      <a className="nav-item" href={source} target="_blank" rel="noopener noreferrer"
        aria-label="GitHub" data-tip="GitHub" data-tip-pos="right">
        <Icon name="github" /><span className="nav-label">GitHub</span>
      </a>
    </div>
  );

  return (
    <div className={`app${rail ? ' rail' : ''}`}>
      <header className="topbar">
        <button
          type="button"
          className="icon-btn sidebar-toggle"
          onClick={toggleRail}
          aria-pressed={rail}
          aria-label={rail ? tr('Развернуть меню') : tr('Свернуть меню')}
          data-tip={rail ? tr('Развернуть меню') : tr('Свернуть меню')}
        >
          <Icon name="sidebar" />
        </button>
        <a className="brand" href="/" onClick={onLink}>
          <BrandMark />
          Goat Packer
        </a>
        <div className="topbar-spacer" />
        {utilities}
        <LanguageSwitch />
        <button
          type="button"
          className="icon-btn"
          onClick={toggleTheme}
          aria-label={tr('Переключить тему')}
          data-tip={theme === 'dark' ? tr('Светлая тема') : tr('Тёмная тема')}
          data-tip-align="end"
        >
          <Icon name={theme === 'dark' ? 'sun' : 'moon'} />
        </button>
        {user && <AccountMenu user={user} />}
      </header>
      <div className="app-body">
        <nav className="sidebar" aria-label={tr('Разделы')}>
          {WORK_ITEMS.map(navLink)}
          {(standalone || serverMode) && navLink(JOBS_ITEM)}
          {user?.role === 'ADMIN' && (
            <>
              <div className="nav-sep" />
              {navLink(ADMIN_ITEM)}
            </>
          )}
          {utilities}
          <div
            className="build-tag"
            data-tip-pos="right"
            data-tip={tr('Версия {0}, коммит {1}', __GOAT_BUILD__.version, __GOAT_BUILD__.commit || tr('неизвестен'))}
          >
            {__GOAT_BUILD__.version}
            {__GOAT_BUILD__.commit && <span> · {__GOAT_BUILD__.commit}</span>}
          </div>
        </nav>
        <main className="app-content">{children}</main>
      </div>
    </div>
  );
}
