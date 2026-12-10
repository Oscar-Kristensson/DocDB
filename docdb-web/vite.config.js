import { defineConfig } from "vite";
import { VitePWA } from "vite-plugin-pwa";

// If you deploy to https://<user>.github.io/<repo>/ (a normal project
// repo), Vite needs to know the site lives in a subfolder. Set this to
// your repo name. If you deploy to a user/org page (repo named
// <user>.github.io) or a custom domain, set it to '/'.
const BASE_PATH = "/"; // <-- change to '/<your-repo-name>/'

import fs from "node:fs";
import path from "node:path";

export default defineConfig({
    base: BASE_PATH,
    test: {
        environment: "jsdom",
        globals: true,
    },
    plugins: [
        {
            name: "inject-svg-loader",
            transformIndexHtml(html) {
                const svgPath = path.resolve(
                    import.meta.dirname,
                    "./src/assets/icon_docdb_vector.svg",
                );
                const svgContent = fs.readFileSync(svgPath, "utf-8");
                return html.replace("<!-- SVG_LOADER -->", svgContent);
            },
        },
        VitePWA({
            registerType: "autoUpdate",
            clientsClaim: true,
            skipWaiting: true,
            manifest: {
                name: "Summaries",
                name_localized: {
                    sv: "Sammanfattningar",
                },
                short_name: "Summaries",
                theme_color: "#ffffff",
                background_color: "#c1d3eb",
                display: "standalone",
                start_url: BASE_PATH,
                scope: BASE_PATH,
                icons: [
                    {
                        src: "assets/icons/icon_docdb_vector.svg",
                        sizes: "180x180",
                        type: "image/svg+xml",
                        purpose: "any maskable",
                    },
                    {
                        src: "assets/icons/icon_docdb_192px.png",
                        sizes: "192x192",
                        type: "image/png",
                        purpose: "maskable",
                    },
                    {
                        src: "assets/icons/icon_docdb_300px.webp",
                        sizes: "300x300",
                        type: "image/webp",
                        purpose: "any maskable",
                    },
                ],
                screenshots: [
                    {
                        src: "assets/screenshots/app-screenshot-wide.png",
                        sizes: "2560x1600",
                        type: "image/png",
                        form_factor: "wide",
                        label: "Desktop view of the app",
                    },
                    {
                        src: "assets/screenshots/app-screenshot-narrow.png",
                        sizes: "1281x2856",
                        type: "image/png",
                        form_factor: "narrow",
                        label: "Mobile view of the app",
                    },
                ],
            },
            workbox: {
                runtimeCaching: [
                    {
                        // Hashed node JSON. CacheFirst with no maxAgeSeconds — the
                        // hash guarantees correctness, and on GitHub Pages (no
                        // custom Cache-Control) this rule, not the origin header,
                        // is what makes these files effectively cached forever.
                        urlPattern: ({ url, sameOrigin }) => {
                            return (
                                sameOrigin &&
                                url.pathname.includes("/chunks/chunk-")
                            );
                        },
                        handler: "CacheFirst",
                        options: {
                            cacheName: "nodes-cache",
                            expiration: { maxEntries: 5000 },
                            cacheableResponse: { statuses: [0, 200] },
                        },
                    },
                    {
                        // label/NodeId -> hash index. Must revalidate every visit.
                        urlPattern: ({ url, sameOrigin }) =>
                            sameOrigin &&
                            url.pathname.endsWith("/manifest.json"),
                        handler: "StaleWhileRevalidate",
                        options: { cacheName: "manifest-cache" },
                    },
                    {
                        urlPattern: ({ url, sameOrigin }) =>
                            url.pathname.endsWith(".woff2"),
                        handler: "CacheFirst",
                        options: {
                            cacheName: "font-cache",
                            expiration: { maxEntries: 100 },
                            cacheableResponse: { statuses: [0, 200] },
                        },
                    },
                    {
                        urlPattern: ({ url, sameOrigin }) =>
                            sameOrigin && url.pathname.endsWith("/index.json"),
                        handler: "NetworkFirst",
                        options: {
                            cacheName: "manifest-cache",
                            plugins: [
                                {
                                    // Ensure non-200 responses are not cached
                                    cacheWillUpdate: async ({ response }) => {
                                        if (
                                            response &&
                                            (response.status === 0 ||
                                                response.status === 200)
                                        ) {
                                            return response;
                                        }
                                        return null;
                                    },
                                },
                            ],
                        },
                    },
                    {
                        urlPattern: ({ url, sameOrigin }) =>
                            sameOrigin && url.pathname.includes("db/assets/"),
                        handler: "CacheFirst",
                        options: {
                            cacheName: "images-cache",
                            expiration: { maxEntries: 1000 },
                            cacheableResponse: { statuses: [0, 200] },
                        },
                    },
                ],
            },
        }),
    ],
});
