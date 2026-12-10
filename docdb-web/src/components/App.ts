import { h } from '../framework/component';
import { Document } from './Document';
import * as data from '../data'
import * as db from '../db'
import * as anm from "../animatedFigures";
import { hasBook } from '../db/struct';
import * as page from "../page"



export function App(): HTMLElement {
    anm.initialize();
    const chunkStore = data.createChunkStore(db.loadChunk);

    const nav  = h('nav', { class: 'sidebar' }, []) as HTMLElement;
    const host = h('div', { class: 'book-host' }, []) as HTMLElement;

    let current: { id: string; ctrl: AbortController } | null = null;

    let mainfest: db.DBManifest | null = null;

    function openBook(id: string) {
        if (current?.id === id) return;

        current?.ctrl.abort();        // stops observers, in-flight loads, loading screen
        host.replaceChildren();       // drop the old DOM
        window.scrollTo(0, 0);

        const ctrl = new AbortController();
        current = { id, ctrl };
        host.appendChild(Document(id, chunkStore, ctrl.signal));

        nav.querySelectorAll('button').forEach(b =>
            b.classList.toggle('active', b.dataset.book === id));
    }

    function navigate(id: string) {
        history.pushState({}, '', `?book=${encodeURIComponent(id)}`);
        openBook(id);
    }

    // Back/forward buttons
    window.addEventListener('popstate', () => {
        if (mainfest === null) {
            console.warn("Could not load book since mainfest had not loaded");
            return;
        }


        const bookID = bookFromUrl();
        if (bookID !== null && db.hasBook(bookID, mainfest)) {
            openBook(bookID);
        } else {
            openBook(mainfest.books[0]?.name);
        }
    });

    // Book list comes from manifest.json, which your generator already writes
    db.loadManifest().then(m => {
        mainfest = m;
        m.books.forEach(b => {
            const btn = h('button', { 'data-book': b.name }, [b.name]) as HTMLElement;
            btn.addEventListener('click', () => {
                navigate(b.name)
            });
            nav.appendChild(btn);
        });
        const bookID = bookFromUrl();

        if (bookID === null || !hasBook(bookID, mainfest)) {
            openBook(m.books[0]?.name);
            return;
        }


        openBook(bookID);
    })
    .catch(error => {
        if (error instanceof db.ManifestVersionError) {
            console.error("The mainfest version does not match, aborted loading", error)
        }
        page.err.showErrorScreen("Failed to load Summaries", "The summaries website is currently experiencing some problems. Try to reloading the page and wait until the page gets back online.")
    })

    ;

    return h('div', { class: 'app' }, [nav, host]) as HTMLElement;
}

function bookFromUrl(): string | null {
    return new URLSearchParams(location.search).get('book');
}
