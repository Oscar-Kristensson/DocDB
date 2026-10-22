import { h } from '../framework/component';
import { Chunk } from './Chunk';
import * as data from '../data'
import * as db from '../db'
import * as anm from "../animatedFigures";




export function App(): HTMLElement {
    anm.initialize();
    const chunkStore: data.ChunkStore = data.createChunkStore(db.loadChunk);
    
    // Create the container element directly
    const appElement = h('div', { class: "document" }, [
    ]) as HTMLElement;

    const bookID: string = "Elkrets";
      db.loadBookIndex(bookID)
        .then(index => {
            index.chunks.forEach(chunk => {
                console.log("Creating chunk", chunk);
                // Append nodes as they arrive
                appElement.appendChild(Chunk(bookID, chunk, chunkStore));
            });
        })
        .catch(e => {
            console.error("Error occurred!", e);
        });

    return h('div', { class: "app" }, [appElement]);
}
