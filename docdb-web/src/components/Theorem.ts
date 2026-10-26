import { h } from '../framework/component';
import * as db from "../db"
import { renderBlock } from './Block';
import type { InlineNode, TheoremKind } from '../db/ast';
import * as i18n from "../i18n"
import * as utils from "../utils"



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

function TheoremTitle(kind: TheoremKind, title: InlineNode[] | null | undefined, lang: i18n.Locale): HTMLElement {
    console.log(kind, title, lang);

    const kindLabel = utils.capitalizeFirstLetter(
        i18n.t("theoremKind", lang)(kind)
    )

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

export function Theorem(block: db.TheoremBlockT, lang: i18n.Locale): HTMLElement {
    return h(
        'div',
        {
            class: `theorem ${block.kind}`,
            id: block.id ?? undefined,
        },
        [
            TheoremTitle(block.kind, block.title, lang),
            h('div', { class: 'content' }, block.body.map(block => renderBlock(block, lang))),
        ]
    );
}
