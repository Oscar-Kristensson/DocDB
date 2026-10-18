import { randint, min } from "../utils"
import { h } from "../framework";
import '../styles/placeholder.css';


const VARIANCE = 100;
const MAX_WIDTH = 700;

function contentWidth(): number {
    return min(document.body.clientWidth * 0.9, MAX_WIDTH);
}

export function PlaceholderLine(length: number | undefined): HTMLElement {
    if (!length) length = contentWidth() - randint(0, VARIANCE);
    return h("div", { class: "placeholder line", style: `width: ${length}px`}, [])
}

export function PlaceholderParagraph(rows: number | undefined): HTMLElement {
    if (!rows) rows = randint(3, 6);

    const children: HTMLElement[] = [];
    for (let i = 0; i < rows; i++) {
        children.push(PlaceholderLine(undefined));
    }

    return h("div", { class: "placeholder paragraph"}, children);
}

/** Image/figure area plus an optional short caption line underneath. */
export function PlaceholderFigure(height: number | undefined, withCaption = true): HTMLElement {
    if (!height) height = randint(180, 320);

    const box = h("div", { class: "box", style: `height: ${height}px` }, []);
    const children = withCaption ? [box, PlaceholderLine(contentWidth() * 0.4)] : [box];

    return h("div", { class: "placeholder figure" }, children);
}

/** Boxed definition: short term/title line followed by a few body lines. */
export function PlaceholderDefinition(rows: number | undefined): HTMLElement {
    if (!rows) rows = randint(2, 4);

    const children: HTMLElement[] = [
        // the "term" line: short and slightly taller
        h("div", { class: "placeholder line term", style: `width: ${contentWidth() * 0.3}px` }, []),
    ];
    for (let i = 0; i < rows; i++) {
        children.push(PlaceholderLine(contentWidth() * 0.9 - randint(0, VARIANCE)));
    }

    return h("div", { class: "placeholder definition" }, children);
}


type PlaceholderFactory = () => HTMLElement;

// Higher weight = more likely to be picked.
const PLACEHOLDER_WEIGHTS: { weight: number; make: PlaceholderFactory }[] = [
    { weight: 50, make: () => PlaceholderParagraph(undefined) },
    { weight: 20, make: () => PlaceholderFigure(undefined) },
    { weight: 30, make: () => PlaceholderDefinition(undefined) },
];

const TOTAL_WEIGHT = PLACEHOLDER_WEIGHTS.reduce((sum, p) => sum + p.weight, 0);

function randomPlaceholder(): HTMLElement {
    let roll = randint(0, TOTAL_WEIGHT - 1);
    for (const p of PLACEHOLDER_WEIGHTS) {
        if (roll < p.weight) return p.make();
        roll -= p.weight;
    }
    return PlaceholderParagraph(undefined); // unreachable, keeps TS happy
}

export function RandomPlaceholders(count: number): HTMLElement[] {
    const placeholders: HTMLElement[] = [];
    let previousWasSpecial = false;

    for (let i = 0; i < count; i++) {
        let el = randomPlaceholder();
        const isSpecial = !el.classList.contains("paragraph");

        // Avoid two figures/definitions back to back, which looks unnatural
        if (isSpecial && previousWasSpecial) {
            el = PlaceholderParagraph(undefined);
        }

        previousWasSpecial = !el.classList.contains("paragraph");
        el.style.animationDelay = `${i * 60}ms`;
        placeholders.push(el);
    }

    return placeholders;
}