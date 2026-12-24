import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import tesseraTheme from '@tessera/docs-theme';

// Published at https://tessera-bricks.github.io/tessera-engine/ ; the pages come from ../docs and the READMEs (tools/sync-docs.py).
export default defineConfig({
  site: 'https://tessera-bricks.github.io',
  base: '/tessera-engine',
  integrations: [starlight({
    title: 'Tessera Engine',
    favicon: '/favicon.png',
    plugins: [tesseraTheme({ product: 'engine' })],
    social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/tessera-bricks/tessera-engine' }],
    sidebar: [{ label: 'Documentation', autogenerate: { directory: '.' } }],
  })],
});
