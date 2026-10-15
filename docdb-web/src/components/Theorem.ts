import { h } from '../framework/component';
import * as db from "../db"
import { renderBlock } from './Block';
import type { InlineNode } from '../db/ast';

function renderTitlePart(part: Record<string, unknown>): HTMLElement | string {
  if ('Text' in part && typeof part.Text === 'string') {
    return part.Text;
  }
  // Unknown/unhandled tag shape — fall back gracefully instead of throwing
  const [tag, value] = Object.entries(part)[0] ?? ['Unknown', ''];
  console.warn(`Theorem title part of type "${tag}" is not explicitly handled`, part);
  return typeof value === 'string' ? value : JSON.stringify(value);
}

function TheoremTitle(kind: string, title: InlineNode[] | null | undefined): HTMLElement {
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
