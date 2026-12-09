import { h } from '../framework/component';
import * as db from '../db/ast';
import { renderBlock, renderInline } from './Block';
import * as i18n from "../i18n"

type SimpleEnvType = db.SimpleEnvBlockT['type'];

// Per-type config. Swap `label` for Swedish strings (or an i18n lookup) later.
const ENV_CONFIG: Record<SimpleEnvType, { label: string; tag: string; collapsible?: boolean }> = {
    definition: { label: 'Definition',  tag: 'div' },
    deep_dive:  { label: 'Deep Dive',   tag: 'details', collapsible: true },
    example:    { label: 'Example',     tag: 'div',     collapsible: true  },
    summary:    { label: 'Summary',     tag: 'aside' },
    proof:      { label: 'Proof',       tag: 'aside' },
};

interface EnvironmentProps {
    type: string;               // css class: "definition", "theorem", ...
    label: string;              // "Definition", "Lemma", ...
    id?: string | null;
    title?: db.InlineNode[] | null;
    body: db.BlockNode[];
    tag?: string;
    collapsible?: boolean;
    extraClass?: string;
}

function EnvTitle(label: string, title?: db.InlineNode[] | null): HTMLElement {
    const hasTitle = !!title?.length;
    return h('div', { class: 'env-title' }, [
        h('span', { class: 'env-label' }, [label + ": "]),
        ...(hasTitle
            ? [h('span', { class: 'env-name' }, title!.map(renderInline))]
            : []),
    ]);
}

export function Environment(p: EnvironmentProps, lang: i18n.Locale): HTMLElement {
    const classes = ['env', p.type, p.extraClass].filter(Boolean).join(' ');
    const title = EnvTitle(p.label, p.title);
    const content = h('div', { class: 'env-content' }, p.body.map(block => renderBlock(block, lang)));

    if (p.collapsible) {
        // <summary> must be the first child of <details>
        const summary = h('summary', { class: 'env-summary' }, [title]);
        return h('details', { class: classes, id: p.id }, [summary, content]);
    }

    return h(p.tag ?? 'div', { class: classes, id: p.id }, [title, content]);
}

// definition | deep_dive | example | summary
export function SimpleEnv(block: db.SimpleEnvBlockT, lang: i18n.Locale): HTMLElement {
    const cfg = ENV_CONFIG[block.type];

    return Environment({
        type: block.type.replace('_', '-'),   // "deep_dive" -> "deep-dive" for CSS
        label: cfg.label,
        tag: cfg.tag,
        collapsible: cfg.collapsible,
        id: block.id,
        title: block.title,
        body: block.body,
    }, lang);
}

// Theorem is now just a thin wrapper over the same component
// NOTE: There is a bug where the comment above is incorrect
const THEOREM_LABELS: Record<db.TheoremKind, string> = {
    theorem: 'Theorem',
    lemma: 'Lemma',
    corollary: 'Corollary',
    proposition: 'Proposition',
    claim: 'Claim',
};

export function Theorem(block: db.TheoremBlockT, lang: i18n.Locale): HTMLElement {
    return Environment({
        type: 'theorem',
        extraClass: block.kind,
        label: THEOREM_LABELS[block.kind],
        id: block.id,
        title: block.title,
        body: block.body,
    }, lang);
}
