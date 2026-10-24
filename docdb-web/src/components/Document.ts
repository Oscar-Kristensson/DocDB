import { h } from '../framework/component';
import { Chunk } from './Chunk';
import * as data from '../data'
import * as db from '../db'
import { Cover } from './Cover';
import * as ld from "../loadingScreen"


export function Document(bookID: string, chunkStore: data.ChunkStore): HTMLElement {
    // Create the container element directly
    const documentElement = h('div', { class: "document" }, [
    ]) as HTMLElement;

    const loadingScreenToken: number = ld.startLoadingScreen(`Laddar in ${bookID}`);


    let _bookIndex: db.DBBookIndex | Promise<db.DBBookIndex> = db.loadBookIndex(bookID);
    async function bookIndex() : Promise<db.DBBookIndex> {
        if (_bookIndex instanceof Promise)
            return await _bookIndex;

        return _bookIndex;
    }

    bookIndex()
        .then(index => {
            documentElement.appendChild(Cover(`${bookID}_cover`, true, index));


            ld.closeLoadingScreen(loadingScreenToken);


            index.chunks.forEach(chunk => {
                // Append nodes as they arrive
                documentElement.appendChild(Chunk(bookID, chunk, chunkStore));
            });
        })
        .catch(e => {
            console.error("Error occurred when loading book index!", e);
        });

    return documentElement;
}
