import type { Locale } from './i18n';

export const publicPages = {
  '/': {
    en: [
      'Goat Packer — 3D Print Plate Packing and Scheduling',
      'Pack more copies of a model on your build plate and schedule print batches. Open an STL or 3MF in your browser. No sign-up or model uploads.',
    ],
    ru: [
      'Goat Packer — упаковка стола и расписание печати',
      'Заполните стол копиями одной модели и составьте расписание печати. Откройте STL или 3MF прямо в браузере — без регистрации и отправки моделей на сервер.',
    ],
  },
  '/printers': {
    en: [
      'Supported 3D Printers and Build Plate Profiles | Goat Packer',
      'Find your 3D printer by model or manufacturer. Check packing dimensions, margins, exclusion zones and test results.',
    ],
    ru: [
      'Поддерживаемые 3D-принтеры и профили столов | Goat Packer',
      'Найдите свой принтер по модели или производителю. Проверьте размеры области раскладки, отступы, запретные зоны и результаты испытаний.',
    ],
  },
  '/pack': {
    en: [
      'STL and 3MF Build Plate Packer | Goat Packer',
      'Arrange copies of one model on a 3D printer bed. Set clearances and rotations, then download an editable 3MF. Your files stay on your device.',
    ],
    ru: [
      'Упаковка стола 3D-принтера из STL или 3MF | Goat Packer',
      'Расставьте копии одной модели на столе. Задайте зазор, подберите угол и скачайте редактируемый 3MF. Файлы остаются на вашем устройстве.',
    ],
  },
  '/schedule': {
    en: [
      '3D Print Batch Scheduler | Goat Packer',
      'Plan daytime and overnight print batches from a packed 3MF. Set working hours and changeover times. Download the schedule and a multi-plate project.',
    ],
    ru: [
      'Расписание серийной 3D-печати | Goat Packer',
      'Рассчитайте дневные и ночные партии по готовому 3MF. Задайте рабочие часы и время смены стола. Скачайте расписание и проект с несколькими столами.',
    ],
  },
} as const;

export function pageMeta(path: string, language: Locale) {
  const basePath =
    path === '/ru' || path === '/ru/'
      ? '/'
      : path.startsWith('/ru/')
        ? path.slice(3)
        : path.startsWith('/printers/')
          ? '/printers'
          : path;
  return Object.hasOwn(publicPages, basePath) ? publicPages[basePath as keyof typeof publicPages][language] : null;
}

export function updateHead(path: string, language: Locale) {
  document.documentElement.lang = language;
  const meta = pageMeta(path, language);
  document.title = meta?.[0] ?? 'Goat Packer';
  document.querySelector('meta[name="description"]')?.setAttribute('content', meta?.[1] ?? '');
  // Only public builds include this tag. Never point a self-hosted instance at the public site.
  const robots = document.querySelector('meta[name="robots"]');
  if (!robots) return;
  robots.setAttribute('content', meta ? 'index,follow' : 'noindex,nofollow');
  const canonical = document.querySelector('link[rel="canonical"]') ?? document.createElement('link');
  if (meta) {
    canonical.setAttribute('rel', 'canonical');
    canonical.setAttribute('href', location.origin + path);
    if (!canonical.isConnected) document.head.append(canonical);
  } else canonical.remove();
  for (const [key, value] of Object.entries({
    title: document.title,
    description: meta?.[1] ?? '',
    locale: language === 'ru' ? 'ru_RU' : 'en_US',
    'locale:alternate': language === 'ru' ? 'en_US' : 'ru_RU',
    url: meta ? location.origin + path : '',
  })) {
    document.querySelector('meta[property="og:' + key + '"]')?.setAttribute('content', value);
  }
  for (const [key, value] of Object.entries({
    title: document.title,
    description: meta?.[1] ?? '',
  })) {
    document.querySelector('meta[name="twitter:' + key + '"]')?.setAttribute('content', value);
  }
  if (path !== '/' && path !== '/ru' && path !== '/ru/') document.querySelector('#product-schema')?.remove();
}
