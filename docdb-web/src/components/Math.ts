import { h } from '../framework/component';
import * as db from "../db"

// Dynamically imports KaTeX
type Katex = typeof import('katex').default;
let katexPromise: Promise<Katex> | null = null;

// Used to load katex
export function loadKatex(): Promise<Katex> {
    if (!katexPromise) {
        katexPromise = import('katex')
            .then(mod => mod.default)
            .catch(err => {
                katexPromise = null; // allow retry on next call
                throw err;
            });
        // CSS is non-critical: don't let it block or break rendering
        import('katex/dist/katex.min.css').catch(e => console.warn(`Failed to load KaTeX CSS: ${e}`));
    }
    return katexPromise;
}



// Renders a KaTeX string into a container element.
// Using renderToString (sync, no network) keeps this cacheable/offline-friendly
// since katex is bundled by Vite rather than loaded from a CDN.
function renderKatex(content: string, displayMode: boolean): HTMLElement {
    const container = h(displayMode ? 'div' : 'span', {
        class: displayMode ? 'block-math' : 'inline-math',
    }, []);

    container.classList.add("loading");


    loadKatex()
        .then(katex => {
            try {
                container.innerHTML = katex.renderToString(content, {
                    displayMode,
                    throwOnError: false, // render a red error span instead of throwing
                    strict: 'warn',
                });
            } catch (err) {
                console.error('KaTeX render error:', err, { content });
                container.textContent = content; // fallback: raw source, still visible
                container.classList.add('math-render-error');
            } finally {
                container.classList.remove("loading");
                container.classList.remove("show");
            }
        })
        .catch(e => console.warn(`Failed to load KaTeX: ${e}`));

    // After 400 ms show unloaded math
    setTimeout(() => {
        if (container.classList.contains("loading")) {
            container.classList.add("show");
        }
    }, 400);


    return container;
}


export function InlineMath(data: db.InlineMathInlineT): HTMLElement {
    return renderKatex(data.content.trim(), false);
}


export function BlockMath(data: db.BlockMathBlockT): HTMLElement {
    const inner = renderKatex(data.content.trim(), true);

    const wrapper = h('div', {
        class: 'block-math-wrapper',
        ...(data.id ? { id: data.id } : {}),
        ...(data.label ? { 'data-label': data.label } : {}),
    }, [inner]);

    return wrapper;
}