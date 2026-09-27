import { h } from '../framework/component';
import { Chunk } from './Chunk';
import * as data from '../data'
import * as db from '../db'

function TestSection(): HTMLElement {
    return h("section", {}, [
        h("h1", {}, ["This is a test heading!"]),
        h("p", {}, ["This is a paragraph"])
    ])
}

/*
const words = ["Apis", "Bananer", "Många", "Roliga", "Äter"];
function generateTestText() {
    let text = "";
    for (let i = 0; i < Math.floor(Math.random() * 1000); i++) {
        text += words[Math.floor(Math.random() * 5)] + " ";
    } 
    return text;
}

const testFetcher = async (id: string): Promise<data.ChunkData> => {
  await new Promise((resolve) => setTimeout(resolve, 200));
  return {
    blocks: [
      {
        type: "paragraph",
        body: [{ type: "text", value: generateTestText() }],
      },
    ],
    index: 0,
  };
};*/




export function App(): HTMLElement {
    const chunkStore: data.ChunkStore = data.createChunkStore(db.loadChunk);
    
    // Create the container element directly
    const appElement = h('div', { class: "document" }, [
        TestSection()
    ]) as HTMLElement;

    const bookID: string = "Envariabelsanalys";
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
