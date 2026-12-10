import { cp } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { defineConfig } from 'vite';

const require = createRequire(import.meta.url);

export default defineConfig({
  base: './',
  build: { license: true },
  plugins: [{
    name: 'pdf-resources',
    async closeBundle() {
      const pdfjs = dirname(require.resolve('pdfjs-dist/package.json'));
      await Promise.all(['cmaps', 'standard_fonts', 'wasm'].map(folder =>
        cp(join(pdfjs, folder), join('dist', 'pdfjs', folder), { recursive: true })));
      await Promise.all(['@fontsource-variable/inter', '@fontsource/ibm-plex-mono'].map((font, index) =>
        cp(join('node_modules', font, 'LICENSE'), join('dist', index ? 'IBM-Plex-Mono-LICENSE.txt' : 'Inter-LICENSE.txt'))));
    }
  }]
});
