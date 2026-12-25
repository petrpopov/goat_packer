import { locale, tr } from '@/i18n';
import { useEffect } from 'react';
import { serverMode, standalone } from '@/api/http';
import Icon from '@/components/Icon';
import { trackEvent } from '@/privacy/Analytics';
import PrinterOverview from './PrinterOverview';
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
            {tr('Одна модель. Полный стол.')}
            <br />
            <span>{tr('Без ручной расстановки.')}</span>
          </h1>
          <p className="hero-intro">
            {tr(
              'Goat Packer поворачивает копии с учётом их формы, чтобы на столе 3D-принтера поместилось больше деталей.'
            )}
          </p>
          <div className="hero-links">
            <EntryLink member={member} />
            <PortalLink href={standalone ? '/pack?sample=goat' : '/pack?sample=tag'} className="btn">
              {standalone ? tr('Открыть пример') : tr('Пример с брелоком')}
            </PortalLink>
          </div>
          <a
            href="https://youtu.be/j8WiTKbJ338"
            target="_blank"
            rel="noopener noreferrer"
            className="quiet-link"
            onClick={() => trackEvent('click_demo_video')}
          >
            <Icon name="play" size={20} />
            {tr('Видео (1:04)')}
          </a>
        </div>
        <PlateDemo />
      </section>

      <section id="impact" className="portal-section impact-section">
        <div className="section-heading">
          <h2>{tr('Тираж из 52 фигурок на Snapmaker U1')}</h2>
        </div>
        <div className="impact-grid">
          <article className="impact-card">
            <div className="impact-metric mono">+33</div>
            <h3>{tr('По сравнению с OrcaSlicer')}</h3>
            <p>{tr('Auto Arrange разместил на первом столе 19 фигурок, Goat Packer поместил все 52.')}</p>
          </article>
          <article className="impact-card">
            <div className="impact-metric mono">+8</div>
            <h3>{tr('По сравнению с ручной раскладкой')}</h3>
            <p>{tr('Вручную автор Goat Packer разместил на том же столе 44 фигурки из 52.')}</p>
          </article>
          <article className="impact-card">
            <div className="impact-metric mono">3 → 1</div>
            <h3>{tr('Запуски печати')}</h3>
            <p>{tr('Вместо трёх партий (19 + 19 + 14) весь тираж можно напечатать за один запуск.')}</p>
          </article>
        </div>
        <p className="impact-disclaimer">
          {tr(
            'В OrcaSlicer использовали стандартные настройки Auto Arrange с поворотом. Зазоры не выравнивали. Результат зависит от формы модели, поддержек и зазоров.'
          )}
        </p>
      </section>

      <Benefits />

      <section id="how-it-works" className="portal-section">
        <div className="section-heading">
          <h2>{tr('Как это работает')}</h2>
        </div>
        <div className="how-steps">
          <article>
            <span className="step-num mono">01</span>
            <h3>{tr('Откройте STL или 3MF')}</h3>
            <p>{tr('Goat Packer сохраняет покраску, модификаторы и настройки печати из загруженного 3MF.')}</p>
          </article>
          <article>
            <span className="step-num mono">02</span>
            <h3>{tr('Задайте зазор между копиями')}</h3>
            <p>{tr('Проверьте принтер и запустите упаковку. Goat Packer подберёт углы поворота деталей.')}</p>
          </article>
          <article>
            <span className="step-num mono">03</span>
            <h3>{tr('Скачайте 3MF и проверьте нарезку')}</h3>
            <p>{tr('Откройте готовый стол в Bambu Studio, OrcaSlicer, PrusaSlicer или Creality Print.')}</p>
          </article>
        </div>
      </section>

      <section id="tools" className="portal-section">
        <div className="section-heading">
          <h2>{tr('Инструменты')}</h2>
        </div>
        <div className="tool-trio">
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
          <article className="tool-sheet" id="cli">
            <div className="tool-drawing">
              <ToolFigure kind="cli" />
            </div>
            <div className="tool-description">
              <h3>{tr('Консольная утилита (CLI)')}</h3>
              <p>
                {tr(
                  'Тот же Rust-движок для терминала, скриптов и пакетной сборки 3MF без браузера.'
                )}
              </p>
              <pre className="tool-code">
                <code>{'cargo build --release --locked -p goat-cli'}</code>
              </pre>
              <a
                className="tool-link"
                href={
                  locale() === 'ru'
                    ? 'https://github.com/petrpopov/goat_packer/blob/master/docs/usage.ru.md'
                    : 'https://github.com/petrpopov/goat_packer/blob/master/docs/usage.md'
                }
                target="_blank"
                rel="noopener noreferrer"
              >
                {tr('Документация CLI на GitHub')}
                <Icon name="arrow-right" />
              </a>
            </div>
          </article>
        </div>
      </section>

      <PrinterOverview />

      {standalone && (
        <section className="portal-section compute-options" id="cloud" aria-label={tr('Версии Goat Packer')}>
          <article>
            <h2>{tr('Браузерная версия')}</h2>
            <p>{tr('Бесплатно')}</p>
            <ul>
              <li>{tr('Упаковка и расчёт расписания прямо на вашем устройстве')}</li>
              <li>{tr('Без регистрации, установки и отправки моделей на сервер')}</li>
              <li>{tr('Быстрый расчёт на вашем компьютере (использует несколько ядер процессора)')}</li>
              <li>{tr('Настройка числа потоков под ваш компьютер')}</li>
            </ul>
            <small>{tr('* Не закрывайте вкладку до конца расчёта.')}</small>
          </article>
          <article>
            <h2>{tr('Облачная версия')}</h2>
            <p>{tr('В планах')}</p>
            <ul>
              <li>{tr('Расчёты на сервере без нагрузки на ваш компьютер')}</li>
              <li>{tr('Работа в фоне даже при выключенном компьютере')}</li>
              <li>{tr('Пробная нарезка поддержек и история задач')}</li>
              <li>{tr('Доступ к файлам с любого устройства')}</li>
            </ul>
            <small>{tr('Планируется, если будет спрос. Ориентир — подписка.')}</small>
          </article>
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
              ? tr('Проверьте на своей модели за пару минут')
              : member || !serverMode
                ? tr('Открыть рабочий стол')
                : tr('Соберите первый стол')}
          </h2>
          <p>
            {standalone
              ? tr('Без регистрации и загрузки на сервер. Есть готовый пример для Snapmaker U1.')
              : member || !serverMode
                ? tr('Выберите файл для новой партии или перейдите к расписанию.')
                : tr('Создайте аккаунт и откройте модель.')}
          </p>
        </div>
        <EntryLink member={member} />
      </aside>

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
                    'Откройте STL, выберите принтер и упакуйте стол. Нажмите «В расписание», чтобы разбить тираж на партии.'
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
    </>
  );
}
