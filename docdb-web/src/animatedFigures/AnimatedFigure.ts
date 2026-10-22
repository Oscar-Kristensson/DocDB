import { getFigureDefinition, type Cleanup, type FigureContext } from "./runtime";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

const BASE_CSS = `
:host { display: block; width: 100%; }
svg { display: block; width: 100%; height: 100%; }
.figure-error { color: var(--error-color, #b00020); font-size: 0.9em; }
`;

function parseSVG(source: string): SVGSVGElement {
    const doc = new DOMParser().parseFromString(source, 'image/svg+xml');
    const err = doc.querySelector('parsererror');
    if (err) throw new Error(`Invalid SVG: ${err.textContent}`);
    const el = doc.documentElement;
    if (!(el instanceof SVGSVGElement)) throw new Error('Root element is not <svg>');
    return document.importNode(el, true) as SVGSVGElement;
}

function prefersReducedMotion(): boolean {
    return window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
}

// ---------------------------------------------------------------------------
// Host element
//
// A custom element is used so mount/unmount is detected automatically via
// connectedCallback / disconnectedCallback. That fits the Chunk component,
// which mounts and unmounts its content as it scrolls in and out of view.
// ---------------------------------------------------------------------------

class FigureHost extends HTMLElement {
    private shadow: ShadowRoot;
    private figureName = '';
    private abort: AbortController | null = null;
    private cleanups: Cleanup[] = [];
    private rafId = 0;
    private runId = 0;

    constructor() {
        super();
        this.shadow = this.attachShadow({ mode: 'open' });
    }

    setFigure(name: string) {
        this.figureName = name;
        const def = getFigureDefinition(name);
        if (def?.aspectRatio) this.style.aspectRatio = def.aspectRatio;
    }

    connectedCallback() {
        this.start();
    }

    disconnectedCallback() {
        this.teardown();
    }

    private async start() {
        this.teardown();
        const runId = ++this.runId;
        const abort = new AbortController();
        this.abort = abort;
        const stale = () => runId !== this.runId || abort.signal.aborted;

        const def = getFigureDefinition(this.figureName);
        if (!def) {
            this.showError(`Unknown figure "${this.figureName}".`);
            return;
        }

        try {
            const [svgSource, cssSource, mod] = await Promise.all([
                def.svg(),
                def.css?.() ?? Promise.resolve(''),
                def.script?.() ?? Promise.resolve(undefined),
            ]);
            if (stale()) return;

            // The SVG now defines the host's height; any pre-load ratio was only a placeholder.
            this.style.aspectRatio = mod?.meta?.aspectRatio ?? '';

            const base = document.createElement('style');
            base.textContent = BASE_CSS;
            const style = document.createElement('style');
            style.textContent = cssSource;
            const svg = parseSVG(svgSource);

            this.shadow.replaceChildren(base, style, svg);

            if (mod?.default) {
                const ctx: FigureContext = {
                    host: this,
                    root: this.shadow,
                    svg,
                    signal: abort.signal,
                    reducedMotion: prefersReducedMotion(),
                    frame: (cb) => this.startLoop(cb, runId),
                    onCleanup: (fn) => { this.cleanups.push(fn); },
                };
                const ret = mod.default(ctx);
                if (typeof ret === 'function') this.cleanups.push(ret);
            }
        } catch (err) {
            if (stale()) return;
            console.error(`Figure "${this.figureName}" failed`, err);
            this.showError('Could not load figure.');
        }
    }

    private startLoop(cb: (t: number, dt: number) => void, runId: number) {
        let start = 0;
        let last = 0;
        const tick = (now: number) => {
            if (runId !== this.runId) return;
            if (!start) { start = now; last = now; }
            const t = now - start;
            const dt = now - last;
            last = now;
            try {
                cb(t, dt);
            } catch (err) {
                console.error(`Figure "${this.figureName}" frame error`, err);
                return; // stop the loop on error
            }
            this.rafId = requestAnimationFrame(tick);
        };
        this.rafId = requestAnimationFrame(tick);
    }

    private teardown() {
        this.runId++;
        this.abort?.abort();
        this.abort = null;
        if (this.rafId) { cancelAnimationFrame(this.rafId); this.rafId = 0; }

        const fns = this.cleanups.splice(0).reverse();
        for (const fn of fns) {
            try { fn(); } catch (err) { console.error('Figure cleanup failed', err); }
        }
        this.shadow.replaceChildren();
    }

    private showError(message: string) {
        const base = document.createElement('style');
        base.textContent = BASE_CSS;
        const p = document.createElement('p');
        p.className = 'figure-error';
        p.textContent = message;
        this.shadow.replaceChildren(base, p);
    }
}

if (!customElements.get('animated-figure-host')) {
    customElements.define('animated-figure-host', FigureHost);
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

/**
 * Holds a figure by registry name. The SVG (and optional CSS / script) are
 * loaded when the element is attached to the DOM and torn down when it is
 * detached, so it works with Chunk's mount/unmount cycle.
 */
export function AnimatedFigure(name: string, attr: Record<string, any> = {}): HTMLElement {
    const host = document.createElement('animated-figure-host') as FigureHost;
    for (const [key, value] of Object.entries(attr)) {
        if (value != null && value !== false) host.setAttribute(key, String(value));
    }
    host.setFigure(name);
    console.log(host);
    return host;
}