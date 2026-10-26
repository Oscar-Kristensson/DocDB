import { h, mount } from '../framework/component';
import * as data from '../data'
import { renderChunk } from './Block';
import { RandomPlaceholders } from './Placeholders';
import * as i18n from "../i18n"

function ChunkError(): HTMLElement {
    return h("div", { class: "chunk-content error"}, [
        ...RandomPlaceholders(5)
    ])


}










export function Chunk(
    book: string,
    chunkId: string,
    store: data.ChunkStore,
    signal: AbortSignal,
    scrollRoot: HTMLElement | null,   // the overflow-y: auto container
    lang: i18n.Locale,
): HTMLElement {
    const chunkContainer = h("div", { class: "chunk" }, []);
    chunkContainer.style.minHeight = "1000px";
    chunkContainer.classList.add("unloaded");

    let savedHeight = 0;
    let unmountFunc: (() => void) | null = null;

    // State lives at chunk scope, not inside the observer callback
    let loading = false;
    let visible = false;
    let generation = 0; // bumped on every show/hide to invalidate stale requests

    const clear = () => {
        if (unmountFunc) {
            unmountFunc();
            unmountFunc = null;
        }
    };

    const content_decides_height = (target: HTMLElement, myGen: number) => {
        requestAnimationFrame(() => requestAnimationFrame(() => {
            if (myGen !== generation) return;
            target.style.minHeight = '';
            target.classList.remove("unloaded");
        }));
    }

    const show = (target: HTMLElement) => {
        if (loading || unmountFunc) return; // already loading or mounted
        loading = true;
        const myGen = ++generation;

        store.getChunk(book, chunkId)
            .then(chunk => {
                if (myGen !== generation || !visible) return; // went off-screen meanwhile
                clear();
                unmountFunc = mount(() => renderChunk(chunk, lang), target);
                content_decides_height(target, myGen);

            })
            .catch(e => {
                console.warn(e);
                if (myGen !== generation || !visible) return;
                /*const msg = err instanceof NetworkError
                    ? "You appear to be offline. Reconnect to load this section."
                    : "This section could not be loaded.";*/
                clear(); // never stack error messages
                unmountFunc = mount(() => ChunkError(), target);
                content_decides_height(target, myGen);
            })
            .finally(() => {
                if (myGen === generation) loading = false;
            });
    };

    const hide = (target: HTMLElement) => {
        generation++;      // invalidate any in-flight request
        loading = false;   // allow a fresh request next time

        if (target.offsetHeight > 0) savedHeight = target.offsetHeight;
        if (savedHeight > 0) target.style.minHeight = `${savedHeight}px`;

        clear();
        target.classList.add("unloaded");
    };

    const io = new IntersectionObserver((entries) => {
        // Multiple entries can queue up for one target; only the latest matters
        const entry = entries[entries.length - 1];
        const target = entry.target as HTMLElement;

        visible = entry.isIntersecting;
        if (visible) show(target);
        else hide(target);
    }, { root: scrollRoot, rootMargin: '1000px' });

    io.observe(chunkContainer);

    signal.addEventListener('abort', () => {
        io.disconnect();
        generation++;     // invalidates any pending getChunk().then
        visible = false;
        clear();          // unmounts rendered content
    }, { once: true });

    return chunkContainer;
}
