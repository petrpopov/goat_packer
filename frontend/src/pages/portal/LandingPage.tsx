import { locale, tr } from '@/i18n';
import { useEffect } from 'react';
import { serverMode, standalone } from '@/api/http';
import Icon from '@/components/Icon';
import PlateDemo from './PlateDemo';
import ToolFigure from './ToolFigure';
import { EntryLink, PortalLink } from './PortalFrame';
import { news, questions, tools, freeQuestions } from './content';

const dateFormat = () => new Intl.DateTimeFormat(locale(), {
  day: '2-digit',
  month: '2-digit',
  year: 'numeric',
  timeZone: 'UTC',
});
export default function LandingPage({ member }: { member: boolean }) {
  useEffect(() => {
    if (location.hash) document.getElementById(location.hash.slice(1))?.scrollIntoView();
  }, []);
  return (
    <>
      <section className="portal-hero">
        <div className="hero-type">
          <p className="folio">
            <i />
            {tr('Серийная FDM-печать')}
          </p>
          <h1>
            {tr('Одна модель.')}
            <br />
            <span>{tr('Целый стол')}.</span>
          </h1>
          <p className="hero-intro">
            {standalone ? tr('Откройте один 3MF и получите готовую раскладку. Free работает на вашем компьютере, без регистрации и отправки модели на сервер.') : tr('Goat Packer расставит копии детали на столе принтера и рассчитает, когда запускать следующую партию.')}
          </p>
          <div className="hero-links">
            <EntryLink member={member} />
            <a href="https://youtu.be/j8WiTKbJ338" target="_blank" rel="noopener noreferrer" className="quiet-link">
              <Icon name="play" size={20}/>{tr('Демо · 1:04')}
            </a>
          </div>
        </div>
        <PlateDemo />
      </section>
      <section id="tools" className="portal-section">
        <div className="section-heading">
          <h2>{tr('Инструменты')}</h2>
          <span className="sheet-label">{standalone ? 'Free · 3MF' : '3MF / STL'}</span>
        </div>
        <div className="tool-pair">
          {tools.map((t) => (
            <article key={t.id} className="tool-sheet">
              <div className="tool-drawing">
                <span className="sheet-index mono">{t.number}</span>
                <ToolFigure kind={t.id} />
              </div>
              <div className="tool-description">
                <h3>{t.title}</h3>
                <p>{standalone && t.id === 'pack' ? tr('Многопоточный расчёт в браузере учитывает контур детали, поддержки и границы стола. Скачайте 3MF и проверьте его в слайсере.') : t.text}</p>
                <PortalLink href={`/${t.id}`} className="tool-link">
                  {standalone && t.id === 'schedule' ? tr('Нужен сервер · Подробнее') : t.action}
                  <Icon name="arrow-right" />
                </PortalLink>
              </div>
            </article>
          ))}
        </div>
      </section>
      <section id="news" className="portal-section editorial">
        <div className="editorial-title">
          <p className="folio">{tr('Журнал изменений')}</p>
          <h2>{tr('Новости')}</h2>
        </div>
        <div className="news-list">
          {(standalone ? [
            { date: '2026-12-22', title: 'Goat Packer Free', text: tr('Начните с примера для Snapmaker U1 или выберите свой 3MF.') },
            ...news.slice(0, 2),
          ] : news).map((n) => (
            <article key={n.date}>
              <time className="mono" dateTime={n.date}>
                {dateFormat().format(new Date(n.date))}
              </time>
              <div>
                <h3>{n.title}</h3>
                <p>{n.text}</p>
              </div>
            </article>
          ))}
        </div>
      </section>
      <section id="faq" className="portal-section editorial">
        <div className="editorial-title">
          <p className="folio">{tr('Справка')}</p>
          <h2>{tr('Частые вопросы')}</h2>
        </div>
        <div className="faq-list">
          {(standalone ? freeQuestions() : questions()).map(([q, a]) => (
            <details key={q}>
              <summary>
                {q}
                <Icon name="plus" />
              </summary>
              <p>{a}</p>
            </details>
          ))}
        </div>
      </section>
      <aside className="join-band">
        <div>
          <h2>{member || !serverMode ? tr('Открыть рабочий стол') : tr('Соберите первый стол')}</h2>
          <p>
            {standalone ? tr('Начните с примера для Snapmaker U1 или выберите свой 3MF.') : member || !serverMode
              ? tr('Выберите файл для новой партии или перейдите к расписанию.')
              : tr('Для начала хватит модели и аккаунта. Подписка не нужна.')}
          </p>
        </div>
        <EntryLink member={member} />
      </aside>
    </>
  );
}
