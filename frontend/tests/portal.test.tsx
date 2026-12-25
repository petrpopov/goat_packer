import { expect, test } from 'bun:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { standalone } from '../src/api/http';
import FileDrop from '../src/components/FileDrop';
import LoginPage from '../src/pages/LoginPage';
import LandingPage from '../src/pages/portal/LandingPage';
import PlateDemo, { Plate } from '../src/pages/portal/PlateDemo';
import { plates } from '../src/pages/portal/plates';

test('the landing showcases both real tool URLs without mounting an upload or the packing engine', () => {
  const html = renderToStaticMarkup(<LandingPage member={false} />);
  for (const id of ['impact', 'tools', 'printers', 'cli', 'news', 'faq']) expect(html).toContain(`id="${id}"`);
  for (const path of ['/pack', '/schedule', '/printers']) expect(html).toContain(`href="${path}"`);
  expect(html).not.toContain('aria-label="Пример раскладки"');
  expect(html).toContain('<details>');
  expect(html).toContain('colored_3mf_packer');
  expect(html).toContain('docs/usage.ru.md');
  expect(html).not.toContain('type="file"');
  expect(html).not.toContain('/wasm/');
});

test('real registration asks for credentials, not email; switching to sign-in retains the tool', () => {
  const html = renderToStaticMarkup(
    <QueryClientProvider client={new QueryClient()}>
      <LoginPage step="register" next="/schedule" />
    </QueryClientProvider>
  );
  expect(html).toContain('autoComplete="username"');
  expect(html).toContain('autoComplete="new-password"');
  expect(html).not.toContain('type="email"');
  expect(html).toContain('href="/login?next=%2Fschedule"');
});

test('the file field preserves the full name for its tooltip when the column truncates it', () => {
  const original = 'длинное-название-'.repeat(12) + 'партия.3mf';
  const html = renderToStaticMarkup(<FileDrop file={new File(['test'], original)} onFileChange={() => {}} />);
  expect(html).toContain(`title="${original}"`);
});

test('source and license are accessible without signing in or leaving the current job', async () => {
  const { default: ProjectLinks } = await import('../src/components/ProjectLinks');
  const links = renderToStaticMarkup(<ProjectLinks notices />);
  expect(links).toContain('href="https://github.com/petrpopov/goat_packer');
  expect(links).toContain('href="/LICENSE.txt"');
  expect(links).toContain('href="/THIRD-PARTY.txt"');
  expect(links).toContain('rel="license noopener noreferrer"');
  expect(renderToStaticMarkup(<ProjectLinks />)).not.toContain('THIRD-PARTY');
});

test('both layouts use the same real U1 plate, scale and viewpoint', async () => {
  const raw = await Bun.file(new URL('../../profiles/snapmaker_u1.json', import.meta.url)).json();
  const [packed, auto] = plates;
  expect(plates.map((p) => p.copies.length)).toEqual([52, 19]);
  expect(plates.map((p) => p.rotations.length)).toEqual([2, 1]);
  expect(packed.id).not.toBe(auto.id);
  expect(packed.scale).toBe(auto.scale);
  for (const plate of plates) {
    expect(plate.name).toEqual(raw.printer_name);
    expect(plate.bed.plate).toEqual(raw.plate_outline);
    expect(plate.bed.plate).toHaveLength(43);
    for (const [x, y, a] of plate.copies) {
      const { usable } = plate.bed;
      expect(x > usable.x0 && x < usable.x1 && y > usable.y0 && y < usable.y1).toBe(true);
      expect(plate.rotations).toContain(a);
    }
    for (const [x, y] of plate.bed.plate)
      expect(Math.hypot(x - plate.cx, y - plate.cy) * plate.scale).toBeLessThan(197);
    const markup = renderToStaticMarkup(
      <svg>
        <Plate angle={75} example={plate} />
      </svg>
    );
    expect(markup).toContain('rotate(75)');
    expect(markup.match(/class="demo-drop"/g)).toHaveLength(plate.copies.length);
  }
  // Three rear notches plus the front lip, not the former U1 octagon.
  for (const center of [68, 135.5, 203]) {
    expect(plates[0].bed.plate.some(([x, y]) => Math.abs(x - center) < 1 && y > 271 && y < 274)).toBe(true);
  }
});

test('all supported and plain goat views are WebP, with no sample file needed', async () => {
  for (let i = 0; i < 36; i++) {
    for (const folder of ['', 'supports/']) {
      const file = Bun.file(new URL(`../public/showcase/${folder}${i}.webp`, import.meta.url));
      expect(await file.slice(8, 12).text()).toBe('WEBP');
    }
  }
  const workspace = renderToStaticMarkup(<PlateDemo workspace />);
  expect(workspace).toContain('Показывать поддержки');
  expect(workspace).toContain('первый из трёх столов');
  expect(workspace).toContain('Настройки зазора различались');
  expect(workspace).toContain('checked=""');
  expect(workspace).toContain('Одна фигурка');
  expect(workspace).toContain('href="/showcase/supports/');
  expect(workspace).toContain('width="64" height="64"');
  expect(workspace).not.toContain('.3mf');
});

test('the hero starts packed and links the real U1 comparison to the view-only example', () => {
  const hero = renderToStaticMarkup(<PlateDemo />);
  expect(hero).toContain('OrcaSlicer');
  expect(hero).toContain('Auto Arrange');
  expect(hero).toContain('Goat Packer');
  expect(hero).toContain('Snapmaker U1');
  expect(hero).toMatch(/aria-pressed="false"[^>]*><strong>19<\/strong>/);
  expect(hero).toMatch(/aria-pressed="true"[^>]*><strong>52<\/strong>/);
  expect(hero).toContain('На 174% больше');
  expect(hero).toContain('Для этой модели на Snapmaker U1');
  expect(hero.match(/class="demo-drop"/g)).toHaveLength(52);
  expect(hero).toContain('width="60" height="60"');
  expect(hero).not.toContain('/showcase/supports/');
  expect(hero).not.toContain('Показывать поддержки');
  expect(hero).not.toContain('Сбросить вид');
  expect(hero).not.toContain('Повернуть стол');
  const html = renderToStaticMarkup(<LandingPage member={false} />);
  if (standalone) expect(html).toContain('href="/pack?sample=goat"');
  else expect(html).not.toContain('href="/pack?sample=');
  const impact = html.split('id="impact"')[1].split('</section>')[0];
  expect(impact).toContain('+55–174%');
  expect(impact).toContain('+18%');
  expect(impact).toContain('−50–67%');
  expect(impact).not.toMatch(/\b(19|33|44|52|54)\b|→/);
  expect(html).not.toContain('+30–75%');
  expect(html).not.toContain('+10–20%');
  expect(html).toContain('CLI');
  expect(html).not.toContain('Только стол');
  expect(html).not.toContain('input.3mf');
});
