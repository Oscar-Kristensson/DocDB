import { h, mount } from '../framework/component';
import * as data from '../data'
import { renderChunk } from './Block';




// NOTE: There is a bug where the chunks loaded at once and not dynamically
// Additionally, the chunks are for some reason not cached by the service worker 
export function Chunk(book: string, chunkId: string, store: data.ChunkStore) : HTMLElement {
    const chunkContainer = h("div", { class: "chunk"}, []);

    let savedHeight: number = 0;
    chunkContainer.style.minHeight = "1000px";
    chunkContainer.classList.add("unloaded");

    
    

    const options = {
        rootMargin: '1000px', // margin around the root to prevent popping in
    };


    let unmountFunc: Function | null = null;


    const callback = (entries: IntersectionObserverEntry[], _observer: IntersectionObserver) => {
        entries.forEach(entry => {
            const target = entry.target as HTMLElement;

            if (entry.isIntersecting) {
                console.log("Is intersecting, calling to create", chunkId);
                // Mount full component
                if (!unmountFunc) {
                    store.getChunk(book, chunkId).then(data => {
                        unmountFunc = mount(() => renderChunk(data), target);
                        requestAnimationFrame(() => requestAnimationFrame(() => {
                            target.style.minHeight = '';
                            target.classList.remove("unloaded");
                        }));
                        document.body.classList.remove("loading");
                        document.body.classList.remove("loading-screen");
                    }).catch(e => console.error(`Failed to load chunk: ${e}`));
                }
                
                // Clear inline height lock once rendered so it can grow naturally if needed
                // Wait for the browser to render the newly mounted component
                // before removing the hardcoded height.
                requestAnimationFrame(() => {
                    // Sometimes frameworks need a double rAF to guarantee DOM paint
                    requestAnimationFrame(() => {
                        target.style.minHeight = '';
                    });
                });
            } else {
                // Measure before unmounting to prevent scroll jumping
                if (target.offsetHeight > 0) {
                    savedHeight = target.offsetHeight;
                }

                // Lock container height and clean up child DOM node
                if (savedHeight > 0) {
                    target.style.minHeight = `${savedHeight}px`;
                }
                
                if (unmountFunc) {
                    unmountFunc();
                    unmountFunc = null;
                    target.classList.add("unloaded");
                }
            }
        });    
    }

    const io = new IntersectionObserver(callback, options);
 
    io.observe(chunkContainer);


    return chunkContainer;
}