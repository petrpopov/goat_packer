import { expect, test } from 'bun:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import FileDrop from '../src/components/FileDrop';
import LoginPage from '../src/pages/LoginPage';
import LandingPage from '../src/pages/portal/LandingPage';

test('the landing showcases both real tool URLs without mounting an upload or the packing engine', () => {
  const html = renderToStaticMarkup(<LandingPage member={false} />);
  for (const id of ['tools', 'news', 'faq']) expect(html).toContain(`id="${id}"`);
  for (const path of ['/pack', '/schedule']) expect(html).toContain(`href="${path}"`);
  expect(html).toContain('aria-label="Пример раскладки"');
  expect(html).toContain('<details>');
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
