import { locale, tr } from '@/i18n';
import { openConsent } from './Analytics';

type Sections = [string, string][];
const privacy: Record<'ru' | 'en', Sections> = {
  ru: [
    [
      'Что остаётся на устройстве',
      'Эта политика относится к посетителям бесплатной версии goatpacker.top. В браузере выполняется расчёт и хранятся модели, параметры, результаты и кэш упаковки (IndexedDB). Сайт не отправляет эти файлы на сервер. Удалите отдельную задачу в разделе «Мои задачи» или очистите все данные сайта в браузере. На общем компьютере другие пользователи того же профиля браузера могут увидеть историю.',
    ],
    [
      'Настройки и cookies',
      'Для темы, языка, параметров интерфейса и решения об аналитике используется локальное хранилище браузера (localStorage). В отличие от cookies, эти записи не отправляются автоматически с запросами. Настройки остаются до изменения или очистки, выбор по аналитике действует 180 дней. Для работы Free не нужны аккаунт, рекламные или аналитические cookies.',
    ],
    [
      'Работа и защита сайта',
      'Чтобы отдать страницу и ограничивать чрезмерный трафик, сервер и хостинг обрабатывают адрес сети (IP), время, запрошенный ресурс и технические заголовки браузера. Это необходимо для работы сайта и защиты законных интересов владельца и пользователей, а не для рекламы. Доступ к техническим данным ограничен обслуживанием и безопасностью. Записи об ошибках и инцидентах могут сохраняться на время диагностики и устранения проблемы.',
    ],
    [
      'Аналитика по выбору',
      'Только с отдельного согласия мы передаём в собственную систему Umami на umami.ezheg.xyz код сайта, домен и обозначение открытого раздела. Umami обрабатывает время, IP и техническую информацию о браузере, чтобы различать посещения и оценивать примерное местоположение. Для сеансов используются вычисляемые идентификаторы. Полные адреса страниц, параметры ссылок, имена файлов и номера задач в статистику не передаются. Записи экрана нет.',
    ],
    [
      'Использование и сроки',
      'Цель — понять, какими разделами пользуются, и улучшать интерфейс. Статистика хранится у владельца, пока нужна для этой цели, затем удаляется или обезличивается. Отзыв останавливает новые отправки, но не удаляет автоматически прежние записи. Данные не продаются. Для доставки писем, обслуживания серверов или исполнения требований закона доступ к необходимым сведениям могут получать соответствующие поставщики услуг или уполномоченные органы. У внешних сайтов, включая GitHub и YouTube, свои правила.',
    ],
    [
      'Ваши права и обращения',
      'Можно запросить информацию об обработке, уточнение, ограничение или удаление данных, возразить против обработки, отозвать согласие и обратиться в Роскомнадзор или суд. Напишите на адрес ниже. Для ответа обрабатываются ваш адрес и содержание письма до решения вопроса или окончания обязательного срока хранения. Не прикладывайте модель и приватные ссылки. Без постоянного идентификатора связать конкретное посещение с вами может быть невозможно.',
    ],
  ],
  en: [
    [
      'What stays on your device',
      'This policy covers visitors to Goat Packer Free at goatpacker.top. Packing runs in the browser. Models, settings, results and the packing cache stay in IndexedDB. The app does not upload those files. Delete a job in My jobs or clear site data in your browser. People using the same browser profile on a shared computer may see your history.',
    ],
    [
      'Preferences and cookies',
      'The browser stores your theme, language, interface preferences and analytics choice in localStorage. Unlike cookies, these records are not automatically attached to requests. Preferences last until changed or cleared. The analytics choice lasts 180 days. Free does not require an account, advertising cookies or analytics cookies.',
    ],
    [
      'Operating and protecting the site',
      'To deliver pages and manage excessive traffic, the server and hosting provider process your IP address, request time, requested resource and technical browser headers. This serves the legitimate interests of the operator and visitors in running and protecting the site, not advertising. Access is limited to operations and security. Error and incident records may be kept while diagnosing and resolving an issue.',
    ],
    [
      'Optional analytics',
      'Only with separate consent, we send the site ID, domain and a general page label to our self-hosted Umami instance at umami.ezheg.xyz. Umami processes time, IP address and technical browser details to distinguish visits and estimate approximate location. It derives session identifiers. We do not send full page URLs, query strings, filenames or job IDs to analytics. Session recording is off.',
    ],
    [
      'Use and retention',
      'We use page counts to understand which sections people visit and improve the interface. The operator keeps statistics while needed for this purpose, then deletes or anonymizes them. Withdrawal stops future reports but does not automatically erase earlier records. We do not sell your data. Mail and hosting providers and competent authorities may access necessary information to deliver messages, maintain infrastructure or comply with law. External sites including GitHub and YouTube have their own policies.',
    ],
    [
      'Your rights and requests',
      'You can request access, correction, restriction or deletion, object to processing, withdraw consent or contact the relevant data protection authority or a court. Use the email address below. Your address and message are used to reply and kept until the issue is resolved or any mandatory retention period expires. Please do not send model files or private links. Without a persistent identifier, we may be unable to link a visit to you.',
    ],
  ],
};
const consent: Record<'ru' | 'en', Sections> = {
  ru: [
    [
      'Добровольный выбор',
      'Нажимая «Согласиться», я отдельно разрешаю владельцу Goat Packer Free автоматически собирать, записывать, хранить и анализировать данные о просмотрах, чтобы измерять посещаемость разделов и улучшать сайт. Пока я не согласился, аналитика выключена. Просмотр страницы и прокрутка не означают согласия.',
    ],
    [
      'Какие данные обрабатываются',
      'В собственную Umami владельца (umami.ezheg.xyz) передаются код сайта, домен и раздел. Сервис обрабатывает время запроса, IP-адрес, технические данные браузера и устройства, примерное местоположение и вычисляемый идентификатор сеанса. Аналитические cookies, запись экрана и рекламные счётчики не используются. Модели, имена файлов и идентификаторы заданий не передаются.',
    ],
    [
      'Как изменить решение',
      'Выбор, версия условий и дата хранятся 180 дней в localStorage этого браузера или до изменения выбора. Внизу сайта или в меню рабочей области откройте «Cookies и аналитика» → «Отозвать согласие». Новые отправки прекратятся без перезагрузки. Предыдущая статистика не удаляется автоматически. Отказ не влияет на упаковку.',
    ],
  ],
  en: [
    [
      'Your choice',
      'By selecting “Accept”, I separately authorize the operator of Goat Packer Free to automatically collect, record, store and analyze page views to measure use of the site and improve its interface. Analytics stays off until I agree. Reading or scrolling is not consent.',
    ],
    [
      'Data covered',
      'The operator’s self-hosted Umami service (umami.ezheg.xyz) receives the site ID, domain and page category. It processes request time, IP address, technical browser and device information, approximate location and a derived session identifier. There are no analytics cookies, screen recordings or advertising trackers. Models, filenames and job IDs are not sent.',
    ],
    [
      'Changing your choice',
      'The decision, policy version and date are saved for 180 days in this browser’s localStorage or until you change your choice. In the footer or workspace menu, open “Cookies & analytics” → “Withdraw consent”. This stops future reports without reloading. Previous statistics are not automatically erased. Declining does not limit packing.',
    ],
  ],
};
export default function LegalPage({ policy }: { policy: boolean }) {
  const language = locale();
  const ru = language === 'ru';
  return (
    <article className="legal-page">
      <p className="folio">Goat Packer Free · {ru ? '22 декабря 2026 г.' : '22 December 2026'} · v1</p>
      <h1>{policy ? tr('Политика обработки данных') : tr('Согласие на аналитику')}</h1>
      <p>
        {ru ? 'Владелец сайта и оператор данных: Пётр Попов.' : 'Website owner and data controller: Petr Popov.'}{' '}
        <a href="mailto:info@goatpacker.top">info@goatpacker.top</a>
      </p>
      <div className="legal-links">
        <button type="button" className="btn" onClick={openConsent}>
          {tr('Cookies и аналитика')}
        </button>
        <a href={policy ? '/analytics-consent' : '/privacy'}>
          {policy ? tr('Согласие на аналитику') : tr('Политика обработки данных')}
        </a>
      </div>
      {(policy ? privacy : consent)[language].map(([heading, text]) => (
        <section key={heading}>
          <h2>{heading}</h2>
          <p>{text}</p>
        </section>
      ))}
      <a href="mailto:info@goatpacker.top">info@goatpacker.top</a>
    </article>
  );
}
