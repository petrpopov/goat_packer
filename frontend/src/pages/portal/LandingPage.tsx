import { locale, tr } from '@/i18n';
import { useEffect } from 'react';
import { serverMode, standalone } from '@/api/http';
import Icon from '@/components/Icon';
import Benefits from './Benefits';
import PlateDemo from './PlateDemo';
import ToolFigure from './ToolFigure';
import { EntryLink, PortalLink } from './PortalFrame';
import { news, questions, tools, freeQuestions } from './content';

const dateFormat = () =>
  new Intl.DateTimeFormat(locale(), {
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
          <h1>
            {tr('Заполните стол')}
            <br />
            <span>{tr('в один клик.')}</span>
          </h1>
          <p className="hero-intro">
            {tr(
              'Загрузите STL или 3MF. Goat Packer плотно расставит копии на столе, а из проекта 3MF перенесёт покраску, модификаторы и настройки печати.'
            )}
          </p>
          <div className="hero-links">
            <EntryLink member={member} />
            <a href="https://youtu.be/j8WiTKbJ338" target="_blank" rel="noopener noreferrer" className="quiet-link">
              <Icon name="play" size={20} />
              {tr('Демо · 1:04')}
            </a>
          </div>
        </div>
        <PlateDemo />
      </section>
      <Benefits />
      <section id="tools" className="portal-section">
        <div className="section-heading">
          <h2>{tr('Инструменты')}</h2>
        </div>
        <div className="tool-pair">
          {tools.map((t) => (
            <article key={t.id} className="tool-sheet">
              <div className="tool-drawing">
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
      {standalone && (
        <section className="portal-section compute-options" id="cloud" aria-label={tr('Где выполняется расчёт')}>
          <article>
            <h2>{tr('Быстрый расчёт в браузере')}</h2>
            <p>{tr('Доступно сейчас · бесплатно')}</p>
            <ul>
              <li>{tr('Упаковка и расписание работают на вашем устройстве без установки и регистрации.')}</li>
              <li>
                {tr('Несколько потоков проверяют варианты раскладки одновременно')} (
                <a href="https://webassembly.org/" target="_blank" rel="noopener noreferrer">
                  WebAssembly
                </a>
                ).
              </li>
              <li>{tr('Вы сами выбираете, сколько потоков отдать упаковщику.')}</li>
              <li>{tr('Модели и история остаются в браузере. До конца расчёта держите вкладку открытой.')}</li>
            </ul>
          </article>
          <article>
            <h2>Goat Packer Cloud</h2>
            <p>{tr('В планах · платная версия')}</p>
            <ul>
              <li>{tr('Расчёты на сервере не займут процессор вашего компьютера.')}</li>
              <li>{tr('Задачи продолжат выполняться, даже если закрыть вкладку или выключить компьютер.')}</li>
              <li>{tr('В личном кабинете будут храниться проекты, результаты и история задач.')}</li>
              <li>{tr('Готовые файлы можно будет скачать с другого устройства.')}</li>
            </ul>
          </article>
        </section>
      )}
      <section id="news" className="portal-section editorial">
        <div className="editorial-title">
          <h2>{tr('Новости')}</h2>
        </div>
        <div className="news-list">
          {(standalone
            ? [
                {
                  date: '2026-12-22',
                  title: tr('STL и расписание в браузере'),
                  text: tr(
                    'Теперь можно открыть STL и передать готовый стол прямо в расписание. Результаты сохраняются в разделе «Мои задачи».'
                  ),
                },
                news[1],
              ]
            : news
          ).map((n) => (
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
          <h2>
            {standalone
              ? tr('Попробуйте на своей модели')
              : member || !serverMode
                ? tr('Открыть рабочий стол')
                : tr('Соберите первый стол')}
          </h2>
          <p>
            {standalone
              ? tr('Выберите STL, 3MF или пример для Snapmaker U1.')
              : member || !serverMode
                ? tr('Выберите файл для новой партии или перейдите к расписанию.')
                : tr('Для начала хватит модели и аккаунта. Подписка не нужна.')}
          </p>
        </div>
        <EntryLink member={member} />
      </aside>
    </>
  );
}
