import { h } from '../framework/component';
import { Chunk } from './Chunk';

function TestSection(): HTMLElement {
    return h("section", {}, [
        h("h1", {}, ["This is a test heading!"]),
        h("p", {}, ["This is a paragraph"])
    ])
}



export function App(): HTMLElement {

    const chunks: HTMLElement[] = [];
    for (let i = 0; i < 100; i++) {
        chunks.push(Chunk());
    }

    return h('div', {class: "app"}, [
        TestSection(),
        ...chunks
    ]);
}
