import { h } from '../framework/component';
import katex from 'katex';
import * as db from "../db"

// Renders a KaTeX string into a container element.
// Using renderToString (sync, no network) keeps this cacheable/offline-friendly
// since katex is bundled by Vite rather than loaded from a CDN.
function renderKatex(content: string, displayMode: boolean): HTMLElement {
    const container = h(displayMode ? 'div' : 'span', {
        class: displayMode ? 'block-math' : 'inline-math',
    }, []);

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
    }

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