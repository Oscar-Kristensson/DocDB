import { h } from '../framework/component';
import { Document } from './Document';
import * as data from '../data'
import * as db from '../db'
import * as anm from "../animatedFigures";




export function App(): HTMLElement {
    anm.initialize();
    const chunkStore: data.ChunkStore = data.createChunkStore(db.loadChunk);

    return h('div', { class: "app" }, [
        Document("Elkretsanalys", chunkStore)
    ]);
}
