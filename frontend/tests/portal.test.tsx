import { expect, test } from 'bun:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import FileDrop from '../src/components/FileDrop';
import LoginPage from '../src/pages/LoginPage';
import LandingPage from '../src/pages/portal/LandingPage';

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

test('the showcase uses the packer contours, tabs and real project placements', async () => {
  const { plates } = await import('../src/pages/portal/plates');
  const expected = [
    ['snapmaker_u1', 52, 43],
    ['p1s', 54, 31],
    ['bambu_a2l', 94, 24],
  ] as const;
  for (const [i, plate] of plates.entries()) {
    const [file, count, points] = expected[i];
    const raw = await Bun.file(new URL('../../profiles/' + file + '.json', import.meta.url)).json();
    expect(plate.bed.plate).toEqual(raw.plate_outline);
    expect(plate.bed.plate).toHaveLength(points);
    expect(plate.copies).toHaveLength(count);
    expect(plate.rotations).toHaveLength(2);
    for (const [x, y, a] of plate.copies) {
      const { usable } = plate.bed;
      expect(x > usable.x0 && x < usable.x1 && y > usable.y0 && y < usable.y1).toBe(true);
      expect(plate.rotations).toContain(a);
    }
    for (const [x, y] of plate.bed.plate)
      expect(Math.hypot(x - plate.cx, y - plate.cy) * plate.scale).toBeLessThan(197);
  }
  // Three rear notches plus the front lip, not the former U1 octagon.
  for (const center of [68, 135.5, 203]) {
    expect(plates[0].bed.plate.some(([x, y]) => Math.abs(x - center) < 1 && y > 271 && y < 274)).toBe(true);
  }
  expect(plates[1].bed.exclusions).toHaveLength(1);
  expect(plates[2].bed.area.x1).toBe(330);
  for (let i = 0; i < 36; i++) {
    expect(await Bun.file(new URL('../public/showcase/' + i + '.webp', import.meta.url)).exists()).toBe(true);
  }
  const html = renderToStaticMarkup(<LandingPage member={false} />);
  for (const entry of plates) expect(html).toContain(entry.name);
  expect(html).toContain('+30–75%');
  expect(html).toContain('+10–20%');
  expect(html).toContain('CLI');
  expect(html).not.toContain('Только стол');
  expect(html).not.toContain('input.3mf');
});
