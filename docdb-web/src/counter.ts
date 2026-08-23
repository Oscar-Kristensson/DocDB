
import { signal, effect } from "./framework/signal"

export function setupCounter(element: HTMLButtonElement) {
    let counter = signal(0);

    effect(() => element.innerText = `Count: ${counter.value}`);
    element.addEventListener("click", () => counter.value++);
}