import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import tesseraTheme from '@tessera/docs-theme';
import { createReadStream, existsSync, statSync } from 'node:fs';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';

// In development the viewer and its demo pages (../web/dist, built by web/build.sh) are served at /tessera-engine/viewer/, where the published site has them,
// so the links to the demo work with the documentation server alone.
const APP = fileURLToPath(new URL('../web/dist/', import.meta.url));
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.ico': 'image/x-icon', '.txt': 'text/plain', '.tsra': 'application/zip', '.mpd': 'text/plain', '.hdr': 'application/octet-stream' };
const serveApp = {
  name: 'serve-viewer-demo',
  hooks: {
    'astro:config:setup': ({ updateConfig }) => updateConfig({ vite: { plugins: [{
      name: 'serve-viewer-demo',
      // before Vite's own handling, so the base path does not turn it into a 404
      configureServer(server) {
        server.middlewares.use((req, res, next) => {
          const m = /^(?:\/tessera-engine)?\/viewer(\/[^?#]*)?/.exec(req.url ?? '');
          if (!m) return next();
          let file = join(APP, normalize(decodeURIComponent(m[1] ?? '/')).replace(/^(\.\.[/\\])+/, ''));
          if (existsSync(file) && statSync(file).isDirectory()) file = join(file, 'index.html');
          if (!existsSync(file)) return next();
          res.setHeader('Content-Type', TYPES[extname(file)] ?? 'application/octet-stream');
          res.setHeader('Cache-Control', 'no-cache');
          createReadStream(file).pipe(res);
        });
      },
    }] } }),
  },
};

// Published at https://tessera-bricks.github.io/tessera-studio/.
// The user documentation is written in src/content/docs (English) and src/content/docs/fr (French);
// the developer pages come from ../docs and the READMEs (tools/sync-docs.py) and are English only.
const group = (label, fr, directory, collapsed = false) => ({ label, translations: { fr }, collapsed, autogenerate: { directory } });


// Published at https://tessera-bricks.github.io/tessera-engine/ ; the pages come from ../docs and the READMEs (tools/sync-docs.py).
export default defineConfig({
  site: 'https://tessera-bricks.github.io',
  base: '/tessera-engine',
  integrations: [serveApp, starlight({
    title: 'Tessera Engine',
    customCss: ['./src/styles/site.css'],
    favicon: '/favicon.png',
    logo: { src: './src/assets/logo.svg', alt: '' },
    plugins: [tesseraTheme({ product: 'engine' })],
    social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/tessera-bricks/tessera-engine' }],
    defaultLocale: 'root',
    locales: { root: { label: 'English', lang: 'en' }, fr: { label: 'Français', lang: 'fr' } },
    sidebar: [
      { label: 'Getting started', translations: { fr: 'Démarrer' }, items: [{ slug: 'overview', label: 'Overview', translations: { fr: 'Présentation' } }, { slug: 'architecture', label: 'Architecture', translations: { fr: 'Architecture' } }] },
      // the web viewer: the element <tessera-viewer> and its JavaScript API
      { label: 'Web viewer', translations: { fr: 'Viewer web' }, items: [{ slug: 'web-viewer', label: 'Web viewer', translations: { fr: 'Viewer web' } }, { label: 'JavaScript API', translations: { fr: 'API JavaScript' }, autogenerate: { directory: 'viewer-api' } }, { label: 'Online demo', translations: { fr: 'Démo en ligne' }, link: '/viewer/demo/', attrs: { target: '_blank' } }] },
      { label: 'Settings', translations: { fr: 'Décors' }, collapsed: true, autogenerate: { directory: 'settings' } },
      { label: 'Scenes and animation', translations: { fr: 'Scènes et animation' }, items: [{ slug: 'staging', translations: { fr: 'Mise en scène' } }, { slug: 'animation', translations: { fr: 'Animation' } }, { slug: 'player', translations: { fr: 'Player' } }, { slug: 'rendering', translations: { fr: 'Rendu' } }, { slug: 'files', translations: { fr: 'Fichiers' } }, { slug: 'instructions', translations: { fr: 'Notice de montage' } }] },
      { label: 'Rust crates', translations: { fr: 'Crates Rust' }, collapsed: true, items: ['crate-tessera-stage', 'crate-tessera-timeline', 'crate-tessera-render', 'crate-tessera-player', 'crate-tessera-web'].map((slug) => ({ slug })) },
    ],
  })],
});
