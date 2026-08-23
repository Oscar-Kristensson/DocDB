import { h } from "./framework/component";
import { signal, effect } from "./framework/signal"

export function Counter(): HTMLElement {
    let counter = signal(0);
    const label = document.createTextNode("");   

    effect(() => label.textContent = `Count: ${counter.value}`);

    return h("button", {type: "button", class: "counter", onClick: () => counter.value++}, [label]);
}