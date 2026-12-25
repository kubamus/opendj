// The openDJ docs, served at opendj.app/docs. Pages are Markdown files in
// src/content/docs; the sidebar below lists them in reading order. The
// controller pages and their sidebar list are written by
// ../tools/controllers.py, which runs here whenever Astro loads this config,
// so `astro build` and `astro dev` always have them.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import { satteri } from '@astrojs/markdown-satteri';
import linksValidator from 'starlight-links-validator';
import mdLinks from './plugins/md-links.mjs';

const base = '/docs/';
execFileSync('python3', ['../tools/controllers.py', '../../res/controllers', '.'], {
  cwd: new URL('.', import.meta.url),
  stdio: 'inherit',
});
const controllers = JSON.parse(
  fs.readFileSync(new URL('./src/controllers.json', import.meta.url), 'utf8'),
);

export default defineConfig({
  site: 'https://opendj.app',
  base,
  // Built into the website's dist/ next to the landing pages (see ../build.sh).
  outDir: '../dist/docs',
  // Pages keep the .html addresses they had under mdBook, which the app's
  // tutorials and older links use (/docs/guide/looping.html).
  build: { format: 'file' },
  trailingSlash: 'never',
  redirects: {
    '/guide/collection-health': '/docs/guide/library-health.html',
    '/controllers/index': '/docs/controllers.html',
  },
  markdown: {
    processor: satteri({ mdastPlugins: [mdLinks({ base, contentDir: './src/content/docs' })] }),
  },
  vite: { server: { fs: { allow: ['..'] } } },
  integrations: [
    starlight({
      title: 'openDJ Docs',
      // English at /docs, Spanish at /docs/es. A page with no translation
      // yet shows the English one under the Spanish address.
      defaultLocale: 'root',
      locales: {
        root: { label: 'English', lang: 'en' },
        es: { label: 'Español', lang: 'es' },
      },
      favicon: '/favicon.png',
      components: {
        SiteTitle: './src/components/SiteTitle.astro',
        Header: './src/components/Header.astro',
        MobileMenuFooter: './src/components/MobileMenuFooter.astro',
      },
      customCss: ['./src/styles/opendj.css'],
      social: [
        { icon: 'github', label: 'GitHub', href: 'https://github.com/openwave-studio/opendj' },
      ],
      editLink: { baseUrl: 'https://github.com/openwave-studio/opendj/edit/main/website/docs/' },
      plugins: [linksValidator({ errorOnRelativeLinks: false })],
      sidebar: [
        { label: 'Introduction', translations: { es: 'Introducción' }, link: '/' },
        {
          label: 'User guide',
          translations: { es: 'Guía de usuario' },
          items: [
            'guide/install',
            'guide/music',
            'guide/filtering',
            'guide/library-health',
            'guide/energy',
            'guide/usb-export',
            'guide/decks',
            'guide/pads',
            'guide/looping',
            'guide/fx',
            'guide/sampler',
            'guide/groove-box',
            'guide/guitar',
            'guide/stems',
            'guide/layouts',
            'guide/skins',
            'guide/lyrics',
            'guide/automix',
            'guide/remote',
            'guide/broadcasting',
            'guide/recorded-sets',
            {
              label: 'Controllers',
              translations: { es: 'Controladores' },
              items: [{ label: 'Overview', slug: 'guide/controllers' }, 'guide/controllers/ddj-flx4'],
            },
            {
              label: 'Supported controllers',
              translations: { es: 'Controladores compatibles' },
              collapsed: true,
              items: [{ label: 'All controllers', link: '/controllers' }, ...controllers],
            },
            'guide/osc',
            'guide/command-line',
            'guide/link',
            'guide/midi-clock',
            'guide/deck-outputs',
            'guide/external-mixer',
            'guide/timecode-vinyl',
            'guide/shortcuts',
            'guide/feedback',
          ],
        },
        { label: 'Developer guide', translations: { es: 'Guía para desarrolladores' }, items: ['dev/build', 'dev/mapping-format', 'dev/controller-mappings', 'dev/skin-tokens', 'dev/skin-icons', 'dev/translating'] },
        { label: 'Specs', translations: { es: 'Especificaciones' }, items: ['spec/controller-mappings'] },
      ],
    }),
  ],
});
