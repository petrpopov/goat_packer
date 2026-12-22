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
        <section className="portal-section editorial local-explainer">
          <h2>{tr('Быстрый расчёт в браузере')}</h2>
          <div>
            <p>
              {tr(
                'Упаковка и расписание рассчитываются прямо на вашем устройстве. То же ядро, что и в консольной версии, работает в браузере'
              )}{' '}
              (
              <a href="https://webassembly.org/" target="_blank" rel="noopener noreferrer">
                WebAssembly
              </a>
              ).
            </p>
            <p>
              {tr(
                'При упаковке на совместимых устройствах несколько ядер процессора проверяют варианты одновременно. Не нужно загружать модель на сайт или ждать в очереди. Не закрывайте вкладку до конца расчёта.'
              )}
            </p>
          </div>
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
      {standalone && (
        <section className="portal-section editorial cloud-plan" id="cloud">
          <h2>Goat Packer Cloud</h2>
          <div>
            <h3>{tr('В планах, ещё не запущен')}</h3>
            <p>
              {tr(
                'Если будет спрос, предложим платную облачную версию. В личном кабинете можно будет хранить проекты и историю задач, открывать результаты с других устройств и запускать расчёты на сервере. Тогда вкладку можно будет закрыть, а компьютер выключить.'
              )}
            </p>
            <p>
              {tr(
                'Сейчас файлы и история остаются только в вашем браузере. Для работы без подписки уже доступны оба инструмента.'
              )}
            </p>
          </div>
        </section>
      )}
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
