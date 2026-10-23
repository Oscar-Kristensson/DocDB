
type Component = () => HTMLElement;

export function h(
    tag: string,
    props: Record<string, any> = {},
    children: (Node | string)[] = []
): HTMLElement {
    const el = document.createElement(tag);
    for (const [key, value] of Object.entries(props)) {
        if (value == null || value === false) continue;
        if (key.startsWith('on') && typeof value === 'function') {
            el.addEventListener(key.slice(2).toLowerCase(), value);
        } else {
            el.setAttribute(key, value === true ? '' : String(value));
        }
    }
    el.append(...children);
    return el;
}

const SVG_NS = "http://www.w3.org/2000/svg";

export function hSVG(
    tag: string,
    props: Record<string, any> = {},
    children: (Node | string)[] = []
): SVGElement {
    const el = document.createElementNS(SVG_NS, tag);
    for (const [key, value] of Object.entries(props)) {
        if (value == null || value === false) continue;
        if (key.startsWith("on") && typeof value === "function") {
            el.addEventListener(key.slice(2).toLowerCase(), value);
        } else {
            el.setAttribute(key, value === true ? "" : String(value));
        }
    }
    el.append(...children);
    return el;
}



export function mount(component: Component, target: HTMLElement): () => void {
    if (!target) console.error("Error when mounting, target was undefined")
    const node = component();
    target.appendChild(node);
    return () => node.remove(); // caller decides when to unmount
}
