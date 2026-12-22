import { readFileSync } from 'node:fs';
import type { Plugin } from 'vite';

// Use the same files in Vite development and in the deployed static bundle.
export function licenseFiles(): Plugin {
  const read = (file: string) => readFileSync(new URL(file, import.meta.url), 'utf8');
  const { dependencies } = JSON.parse(read('./package.json'));
  // React DOM and TanStack Query also ship these runtime dependencies.
  const packages = [...Object.keys(dependencies), 'scheduler', '@tanstack/query-core'].sort();
  const notices = packages.map((name) => {
    const path = `./node_modules/${name}`;
    const { version } = JSON.parse(read(`${path}/package.json`));
    return `## ${name} ${version}\n\n${read(`${path}/LICENSE`)}`;
  });
  const files = new Map([
    ['LICENSE.txt', read('../LICENSE')],
    ['THIRD-PARTY.txt', [read('../THIRD_PARTY.md'), ...notices].join('\n\n')],
  ]);
  return {
    name: 'goat-packer-licenses',
    configureServer(server) {
      server.middlewares.use((request, response, next) => {
        const name = request.url?.split('?')[0].slice(1) ?? '';
        const text = files.get(name);
        if (!text) return next();
        response.setHeader('Content-Type', 'text/plain; charset=utf-8');
        response.end(text);
      });
    },
    generateBundle() {
      for (const [fileName, source] of files) this.emitFile({ type: 'asset', fileName, source });
    },
  };
}
