import { renderToStaticMarkup } from 'react-dom/server';
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { printerDirectory } from './directory';
import { publicPages } from './src/seo';
import { setLanguage, type Locale } from './src/i18n';
import { freeQuestions } from './src/pages/portal/content';

const origin = new URL(process.argv[2]).origin;
const lastmod = new Date().toISOString().slice(0, 10);

const dir = printerDirectory(true);
const printerRows: PrinterDirectoryEntry[] = JSON.parse(dir.__PRINTER_ROWS__);
const printerBrands: [string, number][] = JSON.parse(dir.__PRINTER_BRANDS__);

Object.assign(globalThis, {
  __PRINTER_ROWS__: printerRows,
  __PRINTER_BRANDS__: printerBrands,
  __GOAT_BUILD__: { version: 'Free', commit: process.env.GOAT_COMMIT },
});

const { default: Frame } = await import('./src/pages/portal/PortalFrame');
const { default: Landing } = await import('./src/pages/portal/LandingPage');
const { default: Printers } = await import('./src/pages/portal/PrintersPage');

const template = readFileSync('dist/index.html', 'utf8')
  .replaceAll('https://goatpacker.top/goat-packer.png', origin + '/goat-packer.png')
  .replaceAll('https://goatpacker.top/og-image.png', origin + '/og-image.png');

function escapeHtml(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

function save(file: string, content: string) {
  const full = join('dist', file);
  mkdirSync(join(full, '..'), { recursive: true });
  writeFileSync(full, content);
}

interface RawProfile {
  id: string;
  printer_name: string;
  vendor: string;
  vendor_display?: string;
  printable_area: [number, number, number, number];
  edge_margin_mm: number;
  support_edge_margin_mm?: number;
  exclusion_rectangles?: number[][];
  purge_lines?: number[][];
  printable_polygon?: number[][];
  slicer_kind?: string;
  gui_flavour?: string;
  slicers?: Record<string, string>;
  filament_change_seconds?: number;
  source?: { qualified?: boolean };
  path?: string;
}

const allProfiles = new Map<string, RawProfile>();
for (const profileDir of ['../profiles', '../profiles/browser']) {
  for (const file of readdirSync(profileDir).filter((f) => f.endsWith('.json'))) {
    const raw: RawProfile = JSON.parse(readFileSync(join(profileDir, file), 'utf8'));
    raw.path = (profileDir.endsWith('/browser') ? 'browser/' : '') + file;
    allProfiles.set(raw.id, raw);
  }
}

const BRAND_SLUGS: Record<string, string> = {
  'bambu-lab': 'Bambu Lab',
  snapmaker: 'Snapmaker',
  creality: 'Creality',
  anycubic: 'Anycubic',
  elegoo: 'Elegoo',
  prusa: 'Prusa',
  qidi: 'Qidi',
  sovol: 'Sovol',
  flashforge: 'Flashforge',
  voron: 'Voron',
};

const VENDOR_TO_SLUG = Object.fromEntries(Object.entries(BRAND_SLUGS).map(([slug, vendor]) => [vendor, slug]));

const FLAGSHIP_IDS = [
  'snapmaker_u1',
  'bambu_p1s',
  'bambu_a2l',
  'bambu_lab_x1_carbon',
  'bambu_lab_a1',
  'bambu_lab_a1_mini',
  'bambu_lab_h2d',
  'snapmaker_a350',
  'snapmaker_artisan',
  'snapmaker_j1',
  'prusa_mk4s',
  'prusa_core_one',
  'prusa_xl',
  'creality_k1_max',
  'creality_ender_3_v3',
  'qidi_x_plus_4',
  'anycubic_kobra_3',
  'elegoo_neptune_4_pro',
  'voron_2_4_350',
  'sovol_sv08',
].filter((id) => allProfiles.has(id));

function rowToId(row: PrinterDirectoryEntry): string | undefined {
  for (const [id, profile] of allProfiles) {
    if (profile.path === row.path) return id;
  }
  return undefined;
}

function renderToolContent(tool: 'pack' | 'schedule', lang: Locale) {
  if (lang === 'ru') {
    if (tool === 'pack') {
      return (
        <section className="portal-section">
          <h1>Упаковка стола 3D-принтера из STL или 3MF</h1>
          <p>
            Goat Packer автоматически ищет плотную раскладку копий одной модели на столе 3D-принтера с учётом
            формы детали, её ориентации, зазоров, запретных зон и линии прочистки. Все вычисления
            выполняются локально в браузере через WebAssembly: ваши модели и проекты не загружаются на сервер.
          </p>
          <h2>Как упаковать стол за 3 шага</h2>
          <ol>
            <li>
              <strong>Откройте файл или пример.</strong> Перетащите STL с одной деталью или 3MF с одним объектом. Для
              3MF принтер, покраска, филаменты и модификаторы определятся автоматически; для STL выберите профиль из
              197 принтеров.
            </li>
            <li>
              <strong>Настройте зазор и углы поворота.</strong> Укажите минимальное расстояние между деталями, отступ от
              края стола, учёт поддержек и шаг поворота (например, каждые 5° или 15°) для более плотной раскладки.
            </li>
            <li>
              <strong>Скачайте готовый 3MF.</strong> Проверьте итоговую раскладку на 3D-сцене и скачайте редактируемый
              3MF-проект для OrcaSlicer, Bambu Studio, Snapmaker Orca, PrusaSlicer или Creality Print.
            </li>
          </ol>
          <h2>Поддерживаемые форматы и слайсеры</h2>
          <p>
            Упаковщик работает с бинарными и текстовыми STL, а также с проектами 3MF из Bambu Studio, OrcaSlicer,
            Snapmaker Orca, PrusaSlicer и Creality Print. При работе с 3MF сохраняются многоцветная покраска,
            назначенные экструдеры, модификаторы и параметры печати. Перед запуском печати обязательно проверьте
            превью нарезки в своём слайсере.
          </p>
          <h2>Локальная работа и приватность</h2>
          <p>
            Браузерная версия Goat Packer работает полностью на вашем компьютере без регистрации, очередей и передачи
            файлов в облако. Это подходит как для хобби-печати, так и для коммерческих мини-ферм и продавцов на
            маркетплейсах. Модели, геометрия, настройки профиля и готовые раскладки остаются только на вашем устройстве,
            а при желании вы можете выбрать количество потоков или упаковать встроенный пример с брелоком. Пример с козой показывает готовую раскладку
            и древовидные поддержки без скачивания модели.
          </p>
          <h2>Частые вопросы по упаковке</h2>
          <dl>
            <dt>Какой прирост даёт автоматический подбор углов?</dt>
            <dd>
              На Snapmaker U1 Goat Packer разместил 52 фигурки на одном столе. В том же проекте Auto Arrange в
              OrcaSlicer 2.5.1 с разрешённым поворотом и стандартными отступами слайсера распределил их по трём
              столам: 19, 19 и 14. Результат зависит от формы модели, поддержек и зазора.
            </dd>
            <dt>Учитываются ли древовидные поддержки и башня очистки?</dt>
            <dd>
              Да. В настройках можно включить учёт поддержек, а при работе с многоцветным 3MF пакер сохраняет башню
              очистки и избегает запретных зон стола и линий прочистки конкретного принтера.
            </dd>
            <dt>Как передать заполненный стол в расписание?</dt>
            <dd>
              После завершения раскладки нажмите «В расписание» или откройте сохранённый 3MF на странице{' '}
              <a href="/ru/schedule">планировщика серийной печати</a>, чтобы рассчитать дневные и ночные партии.
            </dd>
          </dl>
          <p>
            Полезные разделы: <a href="/ru/">Главная</a> · <a href="/ru/schedule">Расписание печати</a> ·{' '}
            <a href="/ru/printers">Все 197 профилей принтеров</a> · <a href="/printers/bambu-lab">Bambu Lab</a> ·{' '}
            <a href="/printers/snapmaker">Snapmaker</a>
          </p>
        </section>
      );
    }
    return (
      <section className="portal-section">
        <h1>Расписание серийной 3D-печати</h1>
        <p>
          Планировщик Goat Packer помогает владельцам 3D-принтеров и мини-ферм рассчитать дневные и ночные партии из
          упакованного 3MF-проекта. Инструмент подбирает размер партий под ваше рабочее окно, чтобы принтер не
          простаивал ночью и не заканчивал печать в неудобное время.
        </p>
        <h2>Как составить график печати за 3 шага</h2>
        <ol>
          <li>
            <strong>Передайте упакованный 3MF.</strong> Нажмите «В расписание» после упаковки стола или загрузите
            готовый 3MF с одним заполненным столом (доступен также готовый пример).
          </li>
          <li>
            <strong>Задайте рабочие часы и время смены стола.</strong> Укажите интервал, когда вы можете снимать готовые
            детали и запускать следующую партию, а также время на снятие, очистку и прогрев стола.
          </li>
          <li>
            <strong>Скачайте CSV-график и многостоловый 3MF.</strong> Получите точное время старта и завершения каждой
            партии, количество деталей и единый 3MF-проект со всеми сформированными столами.
          </li>
        </ol>
        <h2>Дневные и ночные партии, AMS и смена филамента</h2>
        <p>
          При многоцветной печати планировщик учитывает поправку времени на смену филамента (AMS / toolchanger), чтобы
          оценка длительности партии совпадала с реальным временем печати и не срывала ночной запуск. Вы можете
          использовать калибровку времени смены из профиля принтера или ввести собственное измеренное значение.
        </p>
        <h2>Для кого подходит планировщик серийной печати</h2>
        <p>
          Инструмент создан для владельцев 3D-принтеров, небольших студий и продавцов на маркетплейсах, которые
          печатают партии брелоков, фигурок, сувениров и технических деталей. Вместо ручного подбора количества копий
          под конец рабочего дня планировщик автоматически формирует полные дневные и длинные ночные столы.
        </p>
        <h2>Совместимость и приватность</h2>
        <p>
          Расчёт расписания выполняется локально в браузере с помощью WebAssembly без отправки моделей на сервер.
          Готовый многостоловый 3MF открывается в Bambu Studio, OrcaSlicer, Snapmaker Orca, PrusaSlicer и Creality
          Print. Ваши модели и производственные файлы никогда не покидают устройство.
        </p>
        <h2>Частые вопросы</h2>
        <dl>
          <dt>Можно ли использовать планировщик отдельно от упаковщика?</dt>
          <dd>
            Да, достаточно загрузить любой 3MF-проект с одним заполненным столом. Если стол ещё не собран, начните с{' '}
            <a href="/ru/pack">упаковщика стола</a> или проверьте готовый пример прямо на странице планировщика.
          </dd>
          <dt>Что означает переход окончания печати на следующий день?</dt>
          <dd>
            Если ночная партия заканчивается после полуночи (например, в 08:30 утра), планировщик показывает время
            завершения следующего дня, чтобы вы сразу видели момент снятия стола перед первой утренней сменой.
          </dd>
          <dt>Какие файлы скачиваются по итогам расчёта?</dt>
          <dd>
            Таблица партий в формате CSV с временем старта и окончания каждой смены, а также единый многостоловый
            3MF-проект, готовый к нарезке в слайсере.
          </dd>
        </dl>
        <p>
          Полезные разделы: <a href="/ru/">Главная</a> · <a href="/ru/pack">Упаковка стола</a> ·{' '}
          <a href="/ru/printers">Каталог принтеров</a>
        </p>
      </section>
    );
  }

  if (tool === 'pack') {
    return (
      <section className="portal-section">
        <h1>STL and 3MF Build Plate Packer</h1>
        <p>
          Goat Packer looks for a dense arrangement of copies of one 3D model on your printer build plate using real
          2D contour nesting, rotation search, clearances, bed exclusion zones, and purge line keepouts. Everything runs
          locally in your browser via WebAssembly—no sign-up and no model uploads.
        </p>
        <h2>3-Step Plate Packing Workflow</h2>
        <ol>
          <li>
            <strong>Open an STL, 3MF, or built-in sample.</strong> Drop a single-part STL or a single-object 3MF file.
            For 3MF projects, the printer profile, color painting, filaments, and modifiers are detected automatically; for
            STL files, pick from 197 printer profiles.
          </li>
          <li>
            <strong>Configure clearances and rotation angles.</strong> Set part-to-part spacing, bed edge margins,
            support clearance, and rotation step angles (such as 5° or 15°) to eliminate wasted gaps between parts.
          </li>
          <li>
            <strong>Download an editable 3MF.</strong> Inspect the packed 3D plate in the browser and export a ready-to-slice
            3MF project for OrcaSlicer, Bambu Studio, Snapmaker Orca, PrusaSlicer, or Creality Print.
          </li>
        </ol>
        <h2>Supported Formats and Slicers</h2>
        <p>
          The packer supports binary and ASCII STL files as well as 3MF projects from Bambu Studio, OrcaSlicer,
          Snapmaker Orca, PrusaSlicer, and Creality Print. When packing 3MF files, Goat Packer preserves multicolor
          painting, filament assignments, modifiers, and print settings. Always review the sliced preview before
          printing.
        </p>
        <h2>Local WebAssembly Execution & Privacy</h2>
        <p>
          All geometry processing and nesting search runs directly on your machine in WebAssembly. Your proprietary
          models and production 3MF files never leave your device, making it safe for print farms, Etsy sellers, and
          hardware teams. There is no account required, no upload queue, and you can adjust CPU thread count or test
          with the keychain before loading your own parts. The goat is a view-only example with tree supports.
        </p>
        <h2>Frequently Asked Questions</h2>
        <dl>
          <dt>How much more fits compared to slicer auto-arrange?</dt>
          <dd>
            Goat Packer fit 52 figurines on a Snapmaker U1 plate. Running OrcaSlicer 2.5.1 Auto Arrange on that
            project with rotations enabled and default spacing split them across three plates: 19, 19 and 14.
            Results depend on part shape, supports and clearance.
          </dd>
          <dt>Does it handle tree supports and prime towers?</dt>
          <dd>
            Yes. You can enable support-aware clearances in settings, and for multicolor 3MF projects the packer keeps
            your prime tower while avoiding printer-specific exclusion zones and purge lines.
          </dd>
          <dt>How do I send a packed plate to the batch scheduler?</dt>
          <dd>
            Click &ldquo;Send to schedule&rdquo; after packing, or open the exported 3MF in the{' '}
            <a href="/schedule">3D Print Batch Scheduler</a>.
          </dd>
        </dl>
        <p>
          Explore more: <a href="/">Home</a> · <a href="/schedule">Batch Scheduler</a> ·{' '}
          <a href="/printers">197 Supported Printers</a> · <a href="/printers/bambu-lab">Bambu Lab</a> ·{' '}
          <a href="/printers/snapmaker">Snapmaker</a> · <a href="/printers/prusa">Prusa</a>
        </p>
      </section>
    );
  }

  return (
    <section className="portal-section">
      <h1>3D Print Batch Scheduler</h1>
      <p>
        Goat Packer&rsquo;s batch scheduler helps 3D print farms and makers plan daytime and overnight print runs from a
        packed 3MF plate. It calculates optimal batch sizes around your working hours so printers stay productive
        overnight without finishing mid-night.
      </p>
      <h2>3-Step Scheduling Workflow</h2>
      <ol>
        <li>
          <strong>Load a packed 3MF plate.</strong> Hand off directly from the <a href="/pack">Build Plate Packer</a>{' '}
          or upload any packed single-plate 3MF (or try the built-in sample project).
        </li>
        <li>
          <strong>Set working hours and changeover time.</strong> Define when you are available to clear the bed and
          start the next batch, plus bed cooling, part removal, and heat-up changeover time.
        </li>
        <li>
          <strong>Download CSV schedule and multi-plate 3MF.</strong> Export a timestamped CSV production schedule and a
          single multi-plate 3MF project containing every planned batch.
        </li>
      </ol>
      <h2>Daytime, Overnight & Multicolor Timing</h2>
      <p>
        For multicolor prints, you can apply filament-change time calibration (AMS / toolchanger) so batch estimates
        match real-world print duration and keep overnight queues on schedule. You can use the built-in printer profile
        value or enter your own measured seconds per filament change.
      </p>
      <h2>Built for Print Farms and Batch Production</h2>
      <p>
        Whether you run a single 3D printer at home or manage a small print farm for Etsy, craft fairs, or hardware
        prototyping, manual batch math wastes hours. Goat Packer automatically sizes daytime runs to finish before you
        step away and packs overnight runs to finish right when your morning shift begins.
      </p>
      <h2>Supported Slicers & Privacy</h2>
      <p>
        Scheduling runs locally in your browser with WebAssembly—no cloud uploads, queues, or accounts required. Output
        multi-plate 3MF projects open cleanly in Bambu Studio, OrcaSlicer, Snapmaker Orca, PrusaSlicer, and Creality
        Print, preserving your part layout and project settings.
      </p>
      <h2>Frequently Asked Questions</h2>
      <dl>
        <dt>Can I schedule a plate I packed in my slicer?</dt>
        <dd>
          Yes—upload any single-plate 3MF with your arranged parts, try the built-in sample project, or start in the{' '}
          <a href="/pack">STL and 3MF Build Plate Packer</a> to maximize copies per plate first.
        </dd>
        <dt>How are overnight finishes displayed?</dt>
        <dd>
          When a batch finishes after midnight, the scheduler clearly marks the next-day completion time so you can
          coordinate morning bed clearing and reload cycles without guesswork.
        </dd>
        <dt>What files do I get?</dt>
        <dd>
          A CSV batch timetable with start/finish timestamps and part counts, plus a single multi-plate 3MF ready to
          slice and print.
        </dd>
      </dl>
      <p>
        Explore more: <a href="/">Home</a> · <a href="/pack">Plate Packer</a> ·{' '}
        <a href="/printers">Supported Printers</a>
      </p>
    </section>
  );
}

function injectHeadAndBody(options: {
  lang: Locale;
  title: string;
  description: string;
  url: string;
  robots: string;
  canonical?: string;
  alternates?: { hreflang: string; href: string }[];
  schemas?: object[];
  bodyHtml: string;
}) {
  const { lang, title, description, url, robots, canonical, alternates = [], schemas = [], bodyHtml } = options;
  const eTitle = escapeHtml(title);
  const eDesc = escapeHtml(description);
  const eUrl = escapeHtml(url);
  const ogLocale = lang === 'ru' ? 'ru_RU' : 'en_US';
  const ogAlt = lang === 'ru' ? 'en_US' : 'ru_RU';

  const headExtras = [
    `<meta name="robots" content="${escapeHtml(robots)}" />`,
    canonical ? `<link rel="canonical" href="${escapeHtml(canonical)}" />` : '',
    ...alternates.map(
      (a) => `<link rel="alternate" hreflang="${escapeHtml(a.hreflang)}" href="${escapeHtml(a.href)}" />`
    ),
    `<meta property="og:url" content="${eUrl}" />`,
    ...schemas.map(
      (s, idx) =>
        `<script${idx === 0 ? ' id="product-schema"' : ''} type="application/ld+json">${JSON.stringify(s)}</script>`
    ),
  ]
    .filter(Boolean)
    .join('\n');

  return template
    .replace('<html lang="en"', `<html lang="${lang}"`)
    .replace(/<title>.*?<\/title>/, `<title>${eTitle}</title>`)
    .replace(/(<meta name="description" content=")[^"]*/, `$1${eDesc}`)
    .replace(/(<meta property="og:locale" content=")[^"]*/, `$1${ogLocale}`)
    .replace(/(<meta property="og:locale:alternate" content=")[^"]*/, `$1${ogAlt}`)
    .replace(/(<meta property="og:title" content=")[^"]*/, `$1${eTitle}`)
    .replace(/(<meta property="og:description" content=")[^"]*/, `$1${eDesc}`)
    .replace(/(<meta name="twitter:title" content=")[^"]*/, `$1${eTitle}`)
    .replace(/(<meta name="twitter:description" content=")[^"]*/, `$1${eDesc}`)
    .replace('</head>', headExtras + '\n</head>')
    .replace('<div id="root"></div>', () => `<div id="root">${bodyHtml}</div>`);
}

function faqSchema(lang: Locale) {
  setLanguage(lang);
  return {
    '@context': 'https://schema.org',
    '@type': 'FAQPage',
    mainEntity: freeQuestions().map(([q, a]) => ({
      '@type': 'Question',
      name: q,
      acceptedAnswer: { '@type': 'Answer', text: a },
    })),
  };
}

function breadcrumbSchema(items: { name: string; item: string }[]) {
  return {
    '@context': 'https://schema.org',
    '@type': 'BreadcrumbList',
    itemListElement: items.map((entry, idx) => ({
      '@type': 'ListItem',
      position: idx + 1,
      name: entry.name,
      item: entry.item,
    })),
  };
}

const sitemapUrls: string[] = [];

// 1. Prerender EN & RU core public pages
for (const lang of ['en', 'ru'] as const) {
  setLanguage(lang);
  for (const [basePath, locales] of Object.entries(publicPages)) {
    const [title, description] = locales[lang];
    const path = lang === 'ru' ? (basePath === '/' ? '/ru/' : '/ru' + basePath) : basePath;
    const url = origin + path;
    const enUrl = origin + basePath;
    const ruUrl = origin + (basePath === '/' ? '/ru/' : '/ru' + basePath);

    const bodyHtml = renderToStaticMarkup(
      <Frame member={false}>
        {basePath === '/' ? (
          <Landing member={false} />
        ) : basePath === '/printers' ? (
          <Printers />
        ) : (
          renderToolContent(basePath === '/pack' ? 'pack' : 'schedule', lang)
        )}
      </Frame>
    );
    if (!bodyHtml.includes('<h1') || !bodyHtml.includes('href="/pack"')) {
      throw Error('Missing public page content: ' + path);
    }

    const schemas: object[] = [];
    if (basePath === '/') {
      schemas.push(
        {
          '@context': 'https://schema.org',
          '@type': 'SoftwareApplication',
          name: 'Goat Packer',
          description,
          applicationCategory: 'DesignApplication',
          operatingSystem: 'Web browser',
          url,
          image: origin + '/og-image.png',
          screenshot: origin + '/goat-packer.png',
          featureList: [
            '2D contour-aware STL and 3MF build plate nesting',
            'Rotation angle search for dense 3D print packing',
            'Preserves 3MF color painting, filaments, and modifiers',
            'Daytime and overnight 3D print batch scheduler',
            'Local WebAssembly execution with no model uploads',
          ],
          sameAs: ['https://github.com/petrpopov/goat_packer'],
          offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
          license: 'https://www.gnu.org/licenses/gpl-3.0.html',
        },
        faqSchema(lang)
      );
    } else if (basePath === '/pack' || basePath === '/schedule') {
      const isPack = basePath === '/pack';
      schemas.push(
        {
          '@context': 'https://schema.org',
          '@type': 'WebApplication',
          name: title.split(' |')[0],
          description,
          applicationCategory: 'DesignApplication',
          operatingSystem: 'Web browser',
          url,
          offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
        },
        {
          '@context': 'https://schema.org',
          '@type': 'HowTo',
          name: title.split(' |')[0],
          description,
          step: isPack
            ? [
                { '@type': 'HowToStep', name: 'Open STL or 3MF', text: 'Load a single-part STL or 3MF model locally.' },
                { '@type': 'HowToStep', name: 'Configure clearances & angles', text: 'Set spacing, margins, and rotation steps.' },
                { '@type': 'HowToStep', name: 'Download 3MF', text: 'Export the packed build plate as an editable 3MF.' },
              ]
            : [
                { '@type': 'HowToStep', name: 'Load packed 3MF', text: 'Send from Packer or upload a packed 3MF plate.' },
                { '@type': 'HowToStep', name: 'Set working hours', text: 'Configure daytime window and changeover time.' },
                { '@type': 'HowToStep', name: 'Export CSV & 3MF', text: 'Download the batch timetable and multi-plate 3MF.' },
              ],
        },
        breadcrumbSchema([
          { name: lang === 'ru' ? 'Главная' : 'Home', item: lang === 'ru' ? ruUrl.replace(/\/(pack|schedule)$/, '/') : origin + '/' },
          { name: title.split(' |')[0], item: url },
        ])
      );
    } else if (basePath === '/printers') {
      schemas.push(
        {
          '@context': 'https://schema.org',
          '@type': 'CollectionPage',
          name: title.split(' |')[0],
          description,
          url,
        },
        breadcrumbSchema([
          { name: lang === 'ru' ? 'Главная' : 'Home', item: lang === 'ru' ? origin + '/ru/' : origin + '/' },
          { name: title.split(' |')[0], item: url },
        ])
      );
    }

    const html = injectHeadAndBody({
      lang,
      title,
      description,
      url,
      robots: 'index,follow',
      canonical: url,
      alternates: [
        { hreflang: 'en', href: enUrl },
        { hreflang: 'ru', href: ruUrl },
        { hreflang: 'x-default', href: enUrl },
      ],
      schemas,
      bodyHtml,
    });

    const outFile =
      lang === 'ru'
        ? basePath === '/'
          ? 'ru/index.html'
          : 'ru/' + basePath.slice(1) + '.html'
        : basePath === '/'
          ? 'index.html'
          : basePath.slice(1) + '.html';
    save(outFile, html);
    sitemapUrls.push(url);
  }
}

// 2. Prerender 10 Brand Pages (/printers/<brand-slug>)
setLanguage('en');
for (const [slug, vendorName] of Object.entries(BRAND_SLUGS)) {
  const models = printerRows.filter((r) => r.vendor === vendorName);
  const url = `${origin}/printers/${slug}`;
  const title = `${vendorName} 3D Printer Build Plate Profiles (${models.length} Models) | Goat Packer`;
  const description = `Pack more 3D prints on ${vendorName} printers. Compare build plate dimensions, edge margins, exclusion zones, and purge lines across ${models.length} ${vendorName} profiles.`;

  const bodyHtml = renderToStaticMarkup(
    <Frame member={false}>
      <section className="portal-section directory">
        <nav aria-label="Breadcrumb">
          <a href="/">Home</a> / <a href="/printers">Printers</a> / <span>{vendorName}</span>
        </nav>
        <h1>{vendorName} 3D Printer Build Plate Profiles</h1>
        <p>
          Goat Packer includes {models.length} build plate profiles for {vendorName} 3D printers. Select a model below
          to launch the browser packer with preconfigured bed dimensions, edge margins, and keepout zones.
        </p>
        <table>
          <thead>
            <tr>
              <th>Model</th>
              <th>Bed Size</th>
              <th>Edge Margin</th>
              <th>Exclusions / Purge</th>
              <th>Action</th>
            </tr>
          </thead>
          <tbody>
            {models.map((m) => {
              const id = rowToId(m);
              const isFlagship = id && FLAGSHIP_IDS.includes(id);
              return (
                <tr key={m.name}>
                  <td>
                    {isFlagship ? <a href={`/printers/model/${id}`}>{m.name}</a> : m.name}
                    {m.tested ? ' (Tested)' : ''}
                  </td>
                  <td className="mono">
                    {m.width} × {m.depth} mm
                  </td>
                  <td className="mono">{m.margin} mm</td>
                  <td>
                    {m.exclusions} exclusion(s), {m.purge} purge line(s)
                  </td>
                  <td>{id ? <a href={`/pack?printer=${id}`}>Pack for {m.name}</a> : <a href="/pack">Open Packer</a>}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
        <p>
          <a href="/printers">← All 10 printer brands</a> · <a href="/pack">Open STL/3MF Packer</a>
        </p>
      </section>
    </Frame>
  );

  const html = injectHeadAndBody({
    lang: 'en',
    title,
    description,
    url,
    robots: 'index,follow',
    canonical: url,
    schemas: [
      {
        '@context': 'https://schema.org',
        '@type': 'CollectionPage',
        name: `${vendorName} 3D Printer Build Plate Profiles`,
        description,
        url,
      },
      breadcrumbSchema([
        { name: 'Home', item: origin + '/' },
        { name: 'Printers', item: origin + '/printers' },
        { name: vendorName, item: url },
      ]),
    ],
    bodyHtml,
  });

  save(`printers/${slug}.html`, html);
  sitemapUrls.push(url);
}

// 3. Prerender Flagship / Tested Printer Detail Pages (/printers/model/<id>)
for (const id of FLAGSHIP_IDS) {
  const profile = allProfiles.get(id)!;
  const vendorName = profile.vendor_display || profile.vendor;
  const brandSlug = VENDOR_TO_SLUG[vendorName] ?? 'printers';
  const [x0, y0, x1, y1] = profile.printable_area;
  const width = Math.round((x1 - x0) * 10) / 10;
  const depth = Math.round((y1 - y0) * 10) / 10;
  const usableW = Math.round((width - 2 * profile.edge_margin_mm) * 10) / 10;
  const usableD = Math.round((depth - 2 * profile.edge_margin_mm) * 10) / 10;
  const exclusions = profile.exclusion_rectangles ?? [];
  const purgeLines = profile.purge_lines ?? [];
  const slicers = profile.slicers ? Object.keys(profile.slicers).join(', ') : profile.slicer_kind || 'OrcaSlicer / Bambu Studio';
  const tested = ['snapmaker_u1', 'bambu_a2l', 'bambu_p1s'].includes(id);

  const url = `${origin}/printers/model/${id}`;
  const title = `${profile.printer_name} Build Plate Profile (${width}×${depth} mm) | Goat Packer`;
  const description = `Pack more parts on the ${profile.printer_name} (${width}×${depth} mm bed, ${profile.edge_margin_mm} mm margin). Check exclusion zones, purge lines, and launch local STL/3MF packing.`;

  const bodyHtml = renderToStaticMarkup(
    <Frame member={false}>
      <section className="portal-section directory">
        <nav aria-label="Breadcrumb">
          <a href="/">Home</a> / <a href="/printers">Printers</a> /{' '}
          <a href={`/printers/${brandSlug}`}>{vendorName}</a> / <span>{profile.printer_name}</span>
        </nav>
        <h1>{profile.printer_name} Build Plate Profile</h1>
        <p>
          {tested
            ? `${profile.printer_name} is production-tested with real prints and slicer verification.`
            : `${profile.printer_name} profile is ready for browser-based STL and 3MF plate packing.`}
        </p>
        <p>
          <a className="btn btn-primary" href={`/pack?printer=${id}`}>
            Pack for {profile.printer_name}
          </a>
        </p>
        <dl>
          <div>
            <dt>Manufacturer</dt>
            <dd>
              <a href={`/printers/${brandSlug}`}>{vendorName}</a>
            </dd>
          </div>
          <div>
            <dt>Build Plate Dimensions</dt>
            <dd className="mono">
              {width} × {depth} mm
            </dd>
          </div>
          <div>
            <dt>Edge Margin</dt>
            <dd className="mono">
              {profile.edge_margin_mm} mm (usable area: {usableW} × {usableD} mm)
            </dd>
          </div>
          <div>
            <dt>Exclusion Zones</dt>
            <dd>
              {exclusions.length > 0
                ? exclusions.map((r) => `[${r.join(', ')}]`).join('; ')
                : 'None'}
            </dd>
          </div>
          <div>
            <dt>Purge Lines</dt>
            <dd>{purgeLines.length > 0 ? `${purgeLines.length} keepout strip(s)` : 'None'}</dd>
          </div>
          <div>
            <dt>Supported Slicers</dt>
            <dd>{slicers}</dd>
          </div>
          {profile.filament_change_seconds ? (
            <div>
              <dt>Filament Change Time</dt>
              <dd className="mono">{profile.filament_change_seconds} s</dd>
            </div>
          ) : null}
        </dl>
        <p>
          <a href={`https://github.com/petrpopov/goat_packer/blob/master/profiles/${profile.path}`} target="_blank" rel="noopener noreferrer">
            View {profile.printer_name} JSON profile on GitHub
          </a>
        </p>
      </section>
    </Frame>
  );

  const html = injectHeadAndBody({
    lang: 'en',
    title,
    description,
    url,
    robots: 'index,follow',
    canonical: url,
    schemas: [
      {
        '@context': 'https://schema.org',
        '@type': 'WebPage',
        name: `${profile.printer_name} Build Plate Profile`,
        description,
        url,
      },
      breadcrumbSchema([
        { name: 'Home', item: origin + '/' },
        { name: 'Printers', item: origin + '/printers' },
        { name: vendorName, item: `${origin}/printers/${brandSlug}` },
        { name: profile.printer_name, item: url },
      ]),
    ],
    bodyHtml,
  });

  save(`printers/model/${id}.html`, html);
  sitemapUrls.push(url);
}

// 4. Prerender private.html with its own title & description
save(
  'private.html',
  injectHeadAndBody({
    lang: 'en',
    title: 'Workspace | Goat Packer',
    description: 'Private workspace and local job history for Goat Packer.',
    url: origin + '/cabinet',
    robots: 'noindex,nofollow',
    bodyHtml: '',
  })
);

// 5. Prerender branded 404.html
const notFoundBody = renderToStaticMarkup(
  <Frame member={false}>
    <section className="portal-notice">
      <h1>Page not found (404)</h1>
      <p>The page you requested does not exist or has moved. Choose one of the tools below:</p>
      <p>
        <a className="btn btn-primary" href="/pack">
          Open Plate Packer
        </a>{' '}
        <a className="btn" href="/schedule">
          Batch Scheduler
        </a>{' '}
        <a className="btn" href="/printers">
          Supported Printers
        </a>{' '}
        <a className="link" href="/">
          Home
        </a>
      </p>
    </section>
  </Frame>
);
save(
  '404.html',
  injectHeadAndBody({
    lang: 'en',
    title: 'Page not found | Goat Packer',
    description: 'The requested page was not found on Goat Packer.',
    url: origin + '/404',
    robots: 'noindex,nofollow',
    bodyHtml: notFoundBody,
  })
);

// 6. robots.txt & sitemap.xml with <lastmod>
save('robots.txt', 'User-agent: *\nAllow: /\nSitemap: ' + origin + '/sitemap.xml\n');
save(
  'sitemap.xml',
  '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n' +
    sitemapUrls.map((u) => `  <url><loc>${escapeHtml(u)}</loc><lastmod>${lastmod}</lastmod></url>`).join('\n') +
    '\n</urlset>\n'
);
