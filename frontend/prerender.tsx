import { renderToStaticMarkup } from 'react-dom/server';
import { readFileSync, writeFileSync } from 'node:fs';
import { printerDirectory } from './directory';
import { publicPages } from './src/seo';
import { setLanguage } from './src/i18n';

const origin = new URL(process.argv[2]).origin;
const dir = printerDirectory(true);
Object.assign(globalThis, {
  __PRINTER_ROWS__: JSON.parse(dir.__PRINTER_ROWS__),
  __PRINTER_BRANDS__: JSON.parse(dir.__PRINTER_BRANDS__),
  __GOAT_BUILD__: { version: 'Free', commit: process.env.GOAT_COMMIT },
});
setLanguage('en');
const { default: Frame } = await import('./src/pages/portal/PortalFrame');
const { default: Landing } = await import('./src/pages/portal/LandingPage');
const { default: Printers } = await import('./src/pages/portal/PrintersPage');
const template = readFileSync('dist/index.html', 'utf8').replaceAll(
  'https://goatpacker.top/goat-packer.png',
  origin + '/goat-packer.png'
);
const save = (file: string, content: string) => writeFileSync('dist/' + file, content);
const schema = {
  '@context': 'https://schema.org',
  '@type': 'SoftwareApplication',
  name: 'Goat Packer',
  applicationCategory: 'DesignApplication',
  operatingSystem: 'Web browser',
  url: origin + '/',
  image: origin + '/goat-packer.png',
  offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
  license: 'https://www.gnu.org/licenses/gpl-3.0.html',
};
for (const [
  path,
  {
    en: [title, description],
  },
] of Object.entries(publicPages)) {
  const url = origin + path;
  const body = renderToStaticMarkup(
    <Frame member={false}>
      {path === '/' ? (
        <Landing member={false} />
      ) : path === '/printers' ? (
        <Printers />
      ) : (
        <section className="portal-section">
          <h1>{title.split(' |')[0]}</h1>
          <p>{description}</p>
          <p>Enable JavaScript and WebAssembly to run this tool in your browser.</p>
          <a href="/printers">Supported printers</a>
        </section>
      )}
    </Frame>
  );
  if (!body.includes('<h1') || !body.includes('href="/pack"')) throw Error('Missing public page content: ' + path);
  const html = template
    .replace(/<title>.*?<\/title>/, '<title>' + title + '</title>')
    .replace(/(<meta (?:name="description"|property="og:description") content=")[^"]*/g, '$1' + description)
    .replace(/(<meta property="og:title" content=")[^"]*/, '$1' + title)
    .replace(
      '</head>',
      '<meta name="robots" content="index,follow" />\n<link rel="canonical" href="' +
        url +
        '" />\n<meta property="og:url" content="' +
        url +
        '" />\n' +
        (path === '/'
          ? '<script id="product-schema" type="application/ld+json">' + JSON.stringify(schema) + '</script>'
          : '') +
        '</head>'
    )
    .replace('<div id="root"></div>', () => '<div id="root">' + body + '</div>');
  save(path === '/' ? 'index.html' : path.slice(1) + '.html', html);
}
save('private.html', template.replace('</head>', '<meta name="robots" content="noindex,nofollow" /></head>'));
save('robots.txt', 'User-agent: *\nAllow: /\nSitemap: ' + origin + '/sitemap.xml\n');
save(
  'sitemap.xml',
  '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n' +
    Object.keys(publicPages)
      .map((path) => '  <url><loc>' + origin + path + '</loc></url>')
      .join('\n') +
    '\n</urlset>\n'
);
