import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { VitePWA } from 'vite-plugin-pwa';

// If you deploy to https://<user>.github.io/<repo>/ (a normal project
// repo), Vite needs to know the site lives in a subfolder. Set this to
// your repo name. If you deploy to a user/org page (repo named
// <user>.github.io) or a custom domain, set it to '/'.
const BASE_PATH = ''; // <-- change to '/<your-repo-name>/'

export default defineConfig({
  base: BASE_PATH,
  plugins: [
    svelte(),
    VitePWA({
      registerType: 'autoUpdate',
      manifest: {
        name: 'DocDB',
        short_name: 'DocDB',
        theme_color: '#1b1d1f',
        background_color: '#edeae1',
        display: 'standalone',
        start_url: BASE_PATH,
        scope: BASE_PATH,
      },
      workbox: {
        runtimeCaching: [
          {
            // Hashed node JSON. CacheFirst with no maxAgeSeconds — the
            // hash guarantees correctness, and on GitHub Pages (no
            // custom Cache-Control) this rule, not the origin header,
            // is what makes these files effectively cached forever.
            urlPattern: ({ url, sameOrigin }) =>
              sameOrigin && /\/nodes\/.*\.json$/.test(url.pathname),
            handler: 'CacheFirst',
            options: {
              cacheName: 'nodes-cache',
              expiration: { maxEntries: 5000 },
              cacheableResponse: { statuses: [0, 200] },
            },
          },
          {
            // label/NodeId -> hash index. Must revalidate every visit.
            urlPattern: ({ url, sameOrigin }) =>
              sameOrigin && url.pathname.endsWith('/manifest.json'),
            handler: 'StaleWhileRevalidate',
            options: { cacheName: 'manifest-cache' },
          },
        ],
      },
    }),
  ],
});