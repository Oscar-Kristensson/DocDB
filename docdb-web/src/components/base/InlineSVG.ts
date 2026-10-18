import { h } from "../../framework";

// Chunks mount and unmount as they scroll in and out of view,
// so cache the fetches to avoid re-requesting the same files.
const textCache = new Map<string, Promise<string>>();

function fetchText(path: string): Promise<string> {
    let cached = textCache.get(path);
    if (!cached) {
        cached = fetch(path).then(res => {
            if (!res.ok) throw new Error(`Failed to load ${path}: ${res.status}`);
            return res.text();
        });
        // Don't cache failures, so a retry is possible
        cached.catch(() => textCache.delete(path));
        textCache.set(path, cached);
    }
    return cached;
}

function parseSVG(source: string): SVGSVGElement {
    const doc = new DOMParser().parseFromString(source, 'image/svg+xml');
    const svg = doc.documentElement;

    if (doc.querySelector('parsererror') || svg.nodeName.toLowerCase() !== 'svg') {
        throw new Error('Invalid SVG');
    }

    // Basic sanitising: strip scripts and inline event handlers
    svg.querySelectorAll('script').forEach(s => s.remove());
    [svg, ...Array.from(svg.querySelectorAll('*'))].forEach(el => {
        for (const attr of Array.from(el.attributes)) {
            if (attr.name.toLowerCase().startsWith('on')) el.removeAttribute(attr.name);
        }
    });

    return document.importNode(svg, true) as unknown as SVGSVGElement;
}

export function InlineSVG(svgPath: string, cssPath: string, attr: Record<string, any>): HTMLElement {
    const container = h('div', attr, []);

    // Shadow DOM scopes the CSS to this SVG so it can't leak into the page
    // (and page styles can't break the SVG). CSS custom properties still inherit.
    const shadow = container.attachShadow({ mode: 'open' });

    Promise.all([fetchText(svgPath), fetchText(cssPath)])
        .then(([svgSource, cssSource]) => {
            const style = document.createElement('style');
            style.textContent = cssSource;

            const svg = parseSVG(svgSource);

            // Let the SVG scale with its container unless it sets its own size
            if (!svg.hasAttribute('width') && !svg.hasAttribute('height')) {
                svg.style.maxWidth = '100%';
                svg.style.height = 'auto';
            }

            shadow.replaceChildren(style, svg);
        })
        .catch(err => {
            console.error('InlineSVG failed', err);
            const msg = document.createElement('p');
            msg.className = 'inline-svg-error';
            msg.textContent = 'Could not load figure.';
            shadow.replaceChildren(msg);
        });

    return container;
}