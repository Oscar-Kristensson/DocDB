import { h } from '../framework/component';
import * as db from "../db"
import { renderBlock } from './Block';
import type { InlineNode } from '../db/ast';

function renderTitlePart(part: Record<string, unknown>): HTMLElement | string {
    console.log(part);
    
    if (!('type' in part) || typeof part.type !== 'string') {
        console.warn("Expected the part to include a type");
        return "(Text)";
    }

    if (!('value' in part)) {
        console.warn("Expected the part to include value")
        return "(Text)";
    }

    if (typeof part.value !== "string") {
        console.warn("Expected part.value to be string")
        return "(Text)";
    }

    return part.value;

  

}

function TheoremTitle(kind: string, title: InlineNode[] | null | undefined): HTMLElement {
    console.log(kind, title);
    const kindLabel = kind.charAt(0).toUpperCase() + kind.slice(1);

    if (!title || title === null) {
        console.warn(`Theorem title is ${title}`, title, kind);
        return h('span', {}, ["Theorem title is null"]);
    }


    if (title.length === 0) {
        return h('strong', { class: 'term' }, [kindLabel]);
    }

    return h('strong', { class: 'term' }, [
        `${kindLabel} (`,
        ...title.map(renderTitlePart),
        ')',
    ]);
}

export function Theorem(block: db.TheoremBlockT): HTMLElement {
    return h(
        'div',
        {
            class: `theorem ${block.kind}`,
            id: block.id ?? undefined,
        },
        [
            TheoremTitle(block.kind, block.title),
            h('div', { class: 'content' }, block.body.map(renderBlock)),
        ]
    );
}
