import { h } from '../framework/component';
import { Chunk } from './Chunk';
import * as data from '../data'
import * as db from '../db'
import { Cover } from './Cover';



export function Document(bookID: string, chunkStore: data.ChunkStore): HTMLElement {
    console.log("Loading book",bookID);
    // Create the container element directly
    const documentElement = h('div', { class: "document" }, [
    ]) as HTMLElement;

    let _bookIndex: db.DBBookIndex | Promise<db.DBBookIndex> = db.loadBookIndex(bookID);
    async function bookIndex() : Promise<db.DBBookIndex> {
        if (_bookIndex instanceof Promise)
            return await _bookIndex;

        return _bookIndex;
    }

    bookIndex()
        .then(index => {
            documentElement.appendChild(Cover("elkrets_cover", true, index.course));


            index.chunks.forEach(chunk => {
                // Append nodes as they arrive
                documentElement.appendChild(Chunk(bookID, chunk, chunkStore));
                console.log(chunk);
            });
        })
        .catch(e => {
            console.error("Error occurred when loading book index!", e);
        });

    return documentElement;
}
