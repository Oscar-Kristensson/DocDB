import { h } from '../framework/component';
import { Chunk } from './Chunk';
import * as data from '../data'
import * as db from '../db'
import { Cover } from './Cover';
import * as page from "../page"
import * as i18n from "../i18n"

export function Document(bookID: string, chunkStore: data.ChunkStore, signal: AbortSignal): HTMLElement {
    const documentElement = h('div', { class: 'document' }, []) as HTMLElement;
    const token = page.ld.startLoadingScreen(i18n.t("loading")(bookID));

    // Abort closes the loading screen too (closing twice should be a no-op in your ld module)
    signal.addEventListener('abort', () => page.ld.closeLoadingScreen(token), { once: true });

    db.loadBookIndex(bookID)
        .then(index => {
            if (signal.aborted) return;          // user already switched away
            documentElement.appendChild(Cover(`${bookID}_cover`, true, index));
            documentElement.setAttribute("lang", index.language);
            page.page.setTitle(index.course);


            index.chunks.forEach(chunk =>
                documentElement.appendChild(Chunk(bookID, chunk, chunkStore, signal, documentElement, index.language)));
        })
        .catch(e => {
            if (!signal.aborted) console.error('Error occurred when loading book index!', e);
        })
        .finally(() => page.ld.closeLoadingScreen(token));   // success or failure

    return documentElement;
}
