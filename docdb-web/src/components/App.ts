import { h } from '../framework/component';

function TestSection(): HTMLElement {
    return h("section", {}, [
        h("h1", {}, ["This is a test heading!"]),
        h("p", {}, ["This is a paragraph"])
    ])
}

export function App(): HTMLElement {

    return h('div', {class: "app"}, [
        TestSection(),
    ]);
}
