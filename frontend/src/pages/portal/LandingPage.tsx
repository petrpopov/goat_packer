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
          <div className="hero-badge">{tr('44 → 52 (+18%) · Snapmaker U1')}</div>
          <h1>
            {tr('Одна модель. Полный стол.')}
            <br />
            <span>{tr('Без ручной расстановки.')}</span>
          </h1>
          <p className="hero-intro">
            {tr(
              'Упаковка по реальному контуру для серийной 3D-печати. Поворачивает копии, чтобы выступ входил в выемку. Из 3MF сохраняет покраску, модификаторы и настройки.'
            )}
          </p>
          <div className="hero-links">
            <EntryLink member={member} />
            <PortalLink href="/pack?sample=tag" className="btn">
              {tr('Открыть пример')}
            </PortalLink>
            <a
              href="https://youtu.be/j8WiTKbJ338"
              target="_blank"
              rel="noopener noreferrer"
              className="quiet-link"
              onClick={() => trackEvent('click_demo_video')}
            >
              <Icon name="play" size={20} />
              {tr('Демо · 1:04')}
            </a>
          </div>
          <p className="hero-disclaimer">
            {tr(
              'Замерено на ряде реальных моделей (например, 44 → 52, +18% на Snapmaker U1); итоговый прирост зависит от формы детали, поддержек и зазоров и не гарантирован для каждой модели.'
            )}
          </p>
        </div>
        <PlateDemo />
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
            <p>{tr('Загрузите свою модель или запустите встроенный пример для Snapmaker U1 прямо в браузере.')}</p>
          </article>
          <article>
            <span className="step-num mono">02</span>
            <h3>{tr('Задайте зазор и подбор угла')}</h3>
            <p>{tr('Для 3MF принтер определится сам; покраска, филаменты и модификаторы сохранятся.')}</p>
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

      <section id="cli" className="portal-section cli-section">
        <div className="cli-copy">
          <h2>{tr('Для разработчиков: CLI и Rust')}</h2>
          <p>
            {tr(
              'Тот же движок упаковки в терминале. Соберите Goat Packer из исходников и упакуйте 3MF локально — без браузера и сервера.'
            )}
          </p>
          <p className="cli-note">
            {tr('Нужен Rust. Замените part.3mf и профиль принтера на свои.')}
          </p>
          <a
            className="tool-link cli-docs"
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
        <div className="cli-terminal">
          <div className="cli-command">
            <span className="cli-label">{tr('Сборка')}</span>
            <pre>
              <code>{'git clone https://github.com/petrpopov/goat_packer.git\ncd goat_packer\ncargo build --release --locked -p goat-cli'}</code>
            </pre>
          </div>
          <div className="cli-command">
            <span className="cli-label">{tr('Запуск')}</span>
            <pre>
              <code>
                {
                  './target/release/colored_3mf_packer --source part.3mf --profile profiles/snapmaker_u1.json --output packed.3mf'
                }
              </code>
            </pre>
          </div>
        </div>
      </section>
    </>
  );
}
