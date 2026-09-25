import { h, mount } from '../framework/component';
import * as data from '../data'
import { renderChunk } from './Block';


function TestBlock(heading: string, text: string): HTMLElement {
    return h('p', { class: 'section-placeholder' }, [
        h("h3", {}, [heading]), 
        text
    ]);
}




export function Chunk(book: string, chunkId: string, store: data.ChunkStore) : HTMLElement {
    const chunkContainer = h("div", { class: "chunk"}, []);

    let savedHeight: number = 0;
    chunkContainer.style.minHeight = "100px";

    
    

    const options = {
        rootMargin: '400px', // margin around the root to prevent poping in
    };


    let unmountFunc: Function | null = null;


    const callback = (entries: IntersectionObserverEntry[], _observer: IntersectionObserver) => {
        entries.forEach(entry => {
            const target = entry.target as HTMLElement;

            if (entry.isIntersecting) {
                // Mount full component
                if (!unmountFunc) {
                    store.getChunk(book, chunkId).then(data => {
                        console.log("Got Data", data);
                        unmountFunc = mount(() => renderChunk(data), target);
                        requestAnimationFrame(() => requestAnimationFrame(() => {
                            target.style.minHeight = '';
                        }));
                    });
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
                }
            }
        });    
    }

    const io = new IntersectionObserver(callback, options);
 
    io.observe(chunkContainer);


    return chunkContainer;
}