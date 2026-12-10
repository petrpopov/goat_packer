import { useEffect } from 'react';
import { serverMode } from '@/api/http';
import Icon from '@/components/Icon';
import PlateDemo from './PlateDemo';
import ToolFigure from './ToolFigure';
import { EntryLink, PortalLink } from './PortalFrame';
import { news, questions, tools } from './content';

const dateFormat = new Intl.DateTimeFormat('ru', {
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
            Серийная FDM-печать
          </p>
          <h1>
            Одна модель.
            <br />
            Целый стол<span>.</span>
          </h1>
          <p className="hero-intro">
            Goat Packer расставит копии детали на столе принтера и рассчитает, когда запускать следующую партию.
          </p>
          <div className="hero-links">
            <EntryLink member={member} />
            <PortalLink href="/#tools" className="quiet-link">
              Об инструментах
            </PortalLink>
          </div>
        </div>
        <PlateDemo />
      </section>
      <section id="tools" className="portal-section">
        <div className="section-heading">
          <h2>Инструменты</h2>
          <span className="sheet-label">3MF / STL</span>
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
                <p>{t.text}</p>
                <PortalLink href={`/${t.id}`} className="tool-link">
                  {t.action}
                  <Icon name="arrow-right" />
                </PortalLink>
              </div>
            </article>
          ))}
        </div>
      </section>
      <section id="news" className="portal-section editorial">
        <div className="editorial-title">
          <p className="folio">Журнал изменений</p>
          <h2>Новости</h2>
        </div>
        <div className="news-list">
          {news.map((n) => (
            <article key={n.date}>
              <time className="mono" dateTime={n.date}>
                {dateFormat.format(new Date(n.date))}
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
          <p className="folio">Справка</p>
          <h2>Частые вопросы</h2>
        </div>
        <div className="faq-list">
          {questions.map(([q, a]) => (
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
          <h2>{member || !serverMode ? 'Открыть рабочий стол' : 'Соберите первый стол'}</h2>
          <p>
            {member || !serverMode
              ? 'Выберите файл для новой партии или перейдите к расписанию.'
              : 'Для начала хватит модели и аккаунта. Подписка не нужна.'}
          </p>
        </div>
        <EntryLink member={member} />
      </aside>
    </>
  );
}
