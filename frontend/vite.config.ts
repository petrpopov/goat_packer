import { printerDirectory } from './directory';
import react from '@vitejs/plugin-react';
import { licenseFiles } from './licenses';
import { fileURLToPath, URL } from 'node:url';
import { execSync } from 'node:child_process';
import { defineConfig, loadEnv } from 'vite';

/** Версия и коммит сборки (в углу меню): образ получает их build-arg'ами, dev — из git. */
function gitCommit(): string {
  try {
    return execSync('git rev-parse --short HEAD', { stdio: ['ignore', 'pipe', 'ignore'] })
      .toString()
      .trim();
  } catch {
    return '';
  }
}
const build = { version: process.env.GOAT_VERSION || 'dev', commit: process.env.GOAT_COMMIT || gitCommit() };

/**
 * Cross-origin isolation (SharedArrayBuffer для потоков WASM-пакера в браузере): те же заголовки, что у gateway
 * (deploy/nginx.conf), иначе локальный расчёт работал бы только на проде.
 */
const isolationHeaders = {
  'Cross-Origin-Opener-Policy': 'same-origin',
  'Cross-Origin-Embedder-Policy': 'require-corp',
};

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), ['VITE_SERVER_MODE', 'VITE_STANDALONE', 'GOAT_API_TARGET']);
  const portal = env.VITE_SERVER_MODE !== 'false';
  // The DB-free API has no /api/v2/auth endpoints. Do not send portal logins to it.
  const target = env.GOAT_API_TARGET ?? (portal ? 'http://127.0.0.1:19191' : 'http://127.0.0.1:19190');
  return {
    plugins: [react(), licenseFiles()],
    define: {
      ...printerDirectory(env.VITE_STANDALONE === 'true'),
      __GOAT_BUILD__: JSON.stringify(build),
      'import.meta.env.VITE_SERVER_MODE': JSON.stringify(String(portal)),
    },
    resolve: {
      alias: {
        '@': fileURLToPath(new URL('./src', import.meta.url)),
      },
    },
    build: {
      // Шрифты — всегда файлами: мелкие подмножества Vite встроил бы как data:, а CSP gateway
      // (font-src 'self') их блокирует — часть глифов на проде падала на системный шрифт.
      assetsInlineLimit: (file) => (/\.(woff2?|ttf|otf)$/.test(file) ? false : undefined),
      // Порог по умолчанию (500 КБ) срабатывает на чанк three.js; он ленивый (сцена грузится только
      // на странице упаковки), главный бандл от него не растёт.
      chunkSizeWarningLimit: 700,
    },
    preview: { headers: isolationHeaders },
    server: {
      // Only the three public catalog entries needed by the landing scene, not the entire repo.
      fs: { allow: ['.', '../profiles/snapmaker_u1.json', '../profiles/p1s.json', '../profiles/bambu_a2l.json'] },
      headers: isolationHeaders,
      port: 3007,
      proxy: {
        '/api': {
          target,
          changeOrigin: true,
        },
      },
    },
  };
});
