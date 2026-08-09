# Site Architecture

Frontend for the interconnected document DB produced by the Rust compiler
(lexer → parser → semantic resolve → `JsonGen`). Covers content model,
caching strategy, PWA/offline support, rendering pipeline, and the
simulation plugin system.

## Requirements

- Maximize caching to minimize server traffic
- Installable PWA, works offline, content explicitly available offline
- Support KaTeX and three.js
- Support showing and running interactive simulations

## 1. Content model: content-addressed nodes

Each `JsonGen`-produced document already carries stable `NodeId`s, a
`symbol_table`, and resolved refs. The frontend build turns this into a
content-addressed store so that caching can be maximally aggressive:

- The compiler emits one JSON file per node/document at build time:
  `/nodes/<hash>.json`, hashed from the file's content (not the `NodeId`).
- A single small **manifest** file (`/manifest.json`) maps stable
  `NodeId`/label → current content hash. This is the only file that needs
  frequent revalidation.
- Hashed node files: `Cache-Control: public, max-age=31536000, immutable`.
- The manifest: short TTL / `must-revalidate`.

Result: the vast majority of bytes served are cached forever by browser,
CDN, and service worker. Updates cost only a small manifest fetch plus
whichever individual nodes actually changed — unrelated nodes stay cached.

This lines up with the "DB-like folder structure" from the project
description: node storage is inherently content-addressed and diffable.

## 2. Caching layers

Three layers, each with a distinct job:

1. **HTTP/CDN caching** — immutable, hashed node JSON as above, fronted by
   a real edge CDN (see Hosting). **Caveat on GitHub Pages specifically:**
   GitHub Pages doesn't allow custom response headers — no `_headers`
   file, no per-path config, nothing. Every file, hashed or not, gets
   GitHub's fixed short cache lifetime (on the order of minutes) via
   Fastly. So on GitHub Pages this layer can't actually deliver
   `max-age=31536000, immutable`; treat it as a thin, short-lived cache
   rather than the "cached forever" layer described below, and let layer
   2 do the real work (see Hosting for how to get true CDN-level control
   later if needed).
2. **Service worker (Workbox via `vite-plugin-pwa`)** — precaches the app
   shell (JS/CSS/fonts) on install; runtime-caches node JSON
   (cache-first) and the manifest (stale-while-revalidate). This is what
   makes the app boot instantly and work offline for anything already
   visited. Critically, a `CacheFirst` Workbox strategy serves straight
   out of Cache Storage on a hit and never consults the origin's
   `Cache-Control` header to decide whether to reuse it — so on hosts
   like GitHub Pages that don't expose header control, **this layer is
   the primary cache authority for hashed node JSON**, not just a
   supplement to HTTP caching. Given content-hashed filenames, a
   `CacheFirst` entry with no `maxAgeSeconds` (content correctness comes
   from the hash, not from expiry) is stronger than relying on
   `immutable` would have been anyway. The gap this leaves: a visitor's
   *first* load, or anyone without an active service worker (disabled,
   certain private-browsing modes), still falls back to plain HTTP
   caching — i.e. GitHub's short default — so cold-path requests and
   overall CDN/origin load aren't improved by the service worker, only
   repeat-visit network round-trips are. Eviction is also now partly on
   us: unlike an HTTP cache, Cache Storage doesn't expire on its own, so
   the manifest-diff logic (§3) should prune `nodes-cache` entries for
   hashes no longer referenced instead of letting it grow unbounded.
3. **IndexedDB** — for content the user explicitly marks "available
   offline" (a whole document or collection, not just recently viewed
   pages). Gives queryability (list what's downloaded, show storage size,
   evict) independent of the browser's opportunistic Cache Storage
   eviction.

## 3. PWA mechanics

- `manifest.json` + icons + `vite-plugin-pwa` (wraps Workbox) — handles SW
  registration, precache manifest generation, and update prompts.
- Explicit **"Save for offline"** action per node/collection: walks the
  node's refs (via `symbol_table`) and body tree, fetches all needed
  hashed JSON + assets, writes them into IndexedDB/Cache Storage, and
  marks them in a small "offline set" index so the SW serves them
  cache-first even under eviction pressure.
- Refresh stale offline content on regained connectivity (background sync
  or a simple "check manifest" on load).

## 4. Rendering pipeline

The JSON block tree (`heading` / `paragraph` / `list` / `func_call` /
`block_math` / ...) maps directly onto a recursive component tree. Two
rules keep heavy libraries out of the base bundle:

- **Code-split KaTeX and three.js.** Dynamically `import()` them only when
  a `block_math`/`inline_math` node or a simulation `func_call` actually
  appears. The "just reading text" path stays small and fast.
- **Simulation plugin registry**, mirroring the compiler's
  `func_registry` (`semantic.rs`): a frontend map from func-call `name` /
  `type` arg → a lazily-imported component exposing a `mount(args)` /
  lifecycle contract. Keeps "referenceable/valid function" (compiler) and
  "known renderer" (frontend) in sync, and each simulation type only pulls
  in three.js when actually rendered.

## 5. Framework: Svelte

Decision: **Svelte (SPA/static build)**, not React or vanilla JS.

Rationale:

- Smallest runtime overhead — matters because KaTeX and three.js are
  already heavy; Svelte leaves more bundle budget for them instead of
  competing with a VDOM runtime.
- Recursive block rendering (the JSON tree above) is a natural fit for a
  self-referencing Svelte component (`<svelte:self>`).
- three.js integration is plain imperative code inside `onMount` /
  `onDestroy` — no wrapper library needed, no VDOM fighting a WebGL render
  loop.
- Compared to vanilla JS: vanilla is fine for the static parts (fetching,
  IndexedDB, service worker, imperative KaTeX/three.js calls), but gets
  genuinely tedious for (a) recursive tree re-rendering when data changes,
  and (b) component lifecycle for stateful widgets — specifically
  mount/unmount of WebGL contexts, which is easy to get wrong (leaked
  contexts hit the browser's hard limit on live WebGL contexts). Svelte
  compiles away to similar imperative DOM code but removes the need to
  hand-write that plumbing.

### Component sketch

Recursive block renderer:

```svelte
<!-- Block.svelte -->
<script>
  export let block;
</script>

{#if block.type === 'heading'}
  <svelte:element this={`h${block.level}`} id={block.id}>
    {#each block.body as inline}<Inline {inline} />{/each}
  </svelte:element>

{:else if block.type === 'paragraph'}
  <p>{#each block.body as inline}<Inline {inline} />{/each}</p>

{:else if block.type === 'list'}
  <svelte:element this={block.ordered ? 'ol' : 'ul'}>
    {#each block.items as item}
      <li>{#each item.blocks as b}<svelte:self block={b} />{/each}</li>
    {/each}
  </svelte:element>

{:else if block.type === 'func_call'}
  <FuncCallBlock {block} />

{:else if block.type === 'block_math'}
  <Math content={block.content} display />
{/if}
```

Lazy-loaded KaTeX:

```svelte
<!-- Math.svelte -->
<script>
  export let content;
  export let display = false;
  let el;

  import { onMount } from 'svelte';
  onMount(async () => {
    const katex = await import('katex');
    katex.default.render(content, el, { displayMode: display, throwOnError: false });
  });
</script>

<span bind:this={el}></span>
```

Simulation dispatcher (mirrors the compiler's `func_registry`):

```svelte
<!-- FuncCallBlock.svelte -->
<script>
  export let block;

  const simulations = {
    orbit: () => import('./sims/OrbitSim.svelte'),
    pendulum: () => import('./sims/PendulumSim.svelte'),
  };

  $: simLoader = block.name === 'simulation'
    ? simulations[block.args.find(a => a.key === 'type')?.value.Str]
    : null;
</script>

{#if simLoader}
  {#await simLoader() then module}
    <svelte:component this={module.default} args={block.args} />
  {/await}
{:else if block.name === 'figure'}
  <FigureBlock {block} />
{/if}
```

Simulation component with proper WebGL lifecycle:

```svelte
<!-- sims/OrbitSim.svelte -->
<script>
  import { onMount, onDestroy } from 'svelte';
  export let args;
  let canvas, renderer, frameId;

  onMount(async () => {
    const THREE = await import('three');
    renderer = new THREE.WebGLRenderer({ canvas });
    // ...scene setup using args...
    const animate = () => { frameId = requestAnimationFrame(animate); renderer.render(scene, camera); };
    animate();
  });

  onDestroy(() => {
    cancelAnimationFrame(frameId);
    renderer?.dispose();
  });
</script>

<canvas bind:this={canvas}></canvas>
```

Service worker runtime caching config (`vite-plugin-pwa`), making Workbox
— not the origin's `Cache-Control` header — the authority for hashed node
JSON, per the caveat in §2:

```js
// vite.config.js
VitePWA({
  registerType: 'autoUpdate',
  workbox: {
    runtimeCaching: [
      {
        // Content-hashed filenames make correctness independent of any
        // expiry, so CacheFirst with no maxAgeSeconds is intentional —
        // a hit is served from Cache Storage without even checking the
        // network or the origin's (GitHub Pages-limited) headers.
        urlPattern: /\/nodes\/.*\.json$/,
        handler: 'CacheFirst',
        options: {
          cacheName: 'nodes-cache',
          expiration: { maxEntries: 5000 },
        },
      },
      {
        // The manifest is the one file that must revalidate, so it
        // stays SWR regardless of hosting choice.
        urlPattern: /\/manifest\.json$/,
        handler: 'StaleWhileRevalidate',
        options: { cacheName: 'manifest-cache' },
      },
    ],
  },
})
```

## 6. Routing

Client-side router keyed on `NodeId`/label, resolved through the
manifest — e.g. `/doc/getting-started` looks up the current hash via
`manifest.json`, then fetches `/nodes/<hash>.json`. Not a fixed file-per-
URL static site; the manifest is the indirection layer that makes
content-hash caching compatible with human-readable, stable URLs.

## 7. Hosting

Static build + CDN, no server needed on the read path (the whole point of
the content-addressed caching design).

- **GitHub Pages** (starting choice) — zero-cost, zero-config, fine for
  getting the site live. The real limitation: no custom response headers
  at all — no `_headers` file, no per-path settings, nothing. Every file
  is served with GitHub's own fixed short cache lifetime via Fastly, so
  the "immutable, cached forever" HTTP layer in §2 isn't achievable here.
  This doesn't break the design, because the service worker (§2, layer 2)
  is built to be the primary cache authority regardless of what the
  origin's headers say — GitHub Pages just means the *cold path* (first
  visit, or no active service worker) is weaker than it would be on a
  host with real header control, and origin/CDN load isn't reduced by the
  service worker the way true immutable caching would. Acceptable
  tradeoff to start with; revisit if cold-path load time or origin
  traffic becomes a real problem.
- **Escape hatch: Cloudflare in front of GitHub Pages** — keep GitHub
  Pages as the origin, point a custom domain at it, and proxy through
  Cloudflare (orange-cloud DNS). Cloudflare's Cache Rules / Transform
  Rules can then override `Cache-Control` for `/nodes/*` before it
  reaches the browser, closing the cold-path gap above without migrating
  hosting at all. Free tier covers this.
- **Cloudflare Pages** — generous free tier, strong edge network, per-path
  `Cache-Control` control natively via a `_headers` file, and Cloudflare
  Workers available nearby if a small dynamic endpoint (search,
  analytics) is ever needed. The natural next step if/when GitHub Pages'
  limitations above start to matter enough to migrate outright.
- **Netlify** — comparable feature set, similar header/redirect config,
  reasonable alternative to Cloudflare Pages.

## 8. Build pipeline (end to end)

1. Rust compiler runs over the source tree, producing:
   - hashed node JSON files (`/nodes/<hash>.json`)
   - the manifest (`NodeId`/label → hash)
2. Svelte app build (Vite) picks up the generated JSON as static assets.
3. `vite-plugin-pwa` generates the service worker / precache manifest for
   the app shell.
4. Deploy the combined static output to Cloudflare Pages (or chosen host)
   behind the CDN, with cache headers set per the rules in §1–2.

## Open items for later passes

- Exact IndexedDB schema for the offline store (per-node vs per-collection
  granularity, storage quota UI).
- Search/backlink index format (separate small JSON vs SQLite via
  `sql.js` vs in-memory graph built from the manifest).
- Simulation plugin contract details (lifecycle hooks beyond mount/unmount,
  how `args`/`body` blocks map to simulation parameters).
- Service worker update/versioning UX (prompt to reload vs silent swap).