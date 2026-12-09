import { type InlineNode, BlockNode, DBChunk } from "../db/ast";
import { InlineMath, BlockMath } from "./Math";
import { Theorem } from "./Theorem"
import { SimpleEnv } from "./Environment";
import { Image } from "./Image";
import * as i18n from "../i18n"
import { Plot } from "./Plot";

// Adjust these imports/helpers as needed based on your project
declare function renderFuncCall(block: any): HTMLElement;

export type Child = Node | string | null | undefined | Child[];

// NOTE: This is a duplicate. Fix!
export function h(
  tag: string,
  props: Record<string, any> = {},
  children: Child[] = []
): HTMLElement {
  const el = document.createElement(tag);

  for (const [key, value] of Object.entries(props)) {
    if (value === null || value === undefined) continue;

    if (key.startsWith('on') && typeof value === 'function') {
      el.addEventListener(key.slice(2).toLowerCase(), value);
    } else {
      el.setAttribute(key, String(value));
    }
  }

  const appendChild = (child: Child) => {
    if (child === null || child === undefined) return;
    if (Array.isArray(child)) {
      child.forEach(appendChild);
    } else {
      el.append(child);
    }
  };

  children.forEach(appendChild);

  return el;
}

export function renderInline(node: InlineNode): HTMLElement | string {
  switch (node.type) {
    case 'text':
      return node.value;
    case 'bold':
      return h('strong', {}, node.body.map(renderInline));
    case 'inline_math':
      return InlineMath(node);
    case 'ref':
      return h('a', { href: `#${node.resolved ?? node.label}` }, [node.label]);
    case 'concept':
      return h('span', { class: 'concept'}, [node.body])
    case 'inline_code':
        return h('span', {}, [node.value])
    case 'italic':
        return h('span', {}, node.body.map(renderInline))
    case 'func_call':
        return h('span', {}, [`Func call ${node.name}`])
    default: {
      console.warn(`Node of type ${JSON.stringify(node)} is not supported`)
      const _exhaustive: never = node;
      return _exhaustive;
    }
  }
}

export function renderBlock(block: BlockNode, lang: i18n.Locale): HTMLElement {
    switch (block.type) {
        case 'heading':
            return h(`h${block.level + 1}`, { id: block.id }, block.body.map(renderInline));
        case 'paragraph':
            return h('p', {}, block.body.map(renderInline));
        case 'block_math':
            return BlockMath(block);
        case 'code_block':
            return h('pre', {}, [h('code', { class: `lang-${block.language}` }, [block.content])]);
        case 'image':
            return Image(block);
        case 'func_call':
            return renderFuncCall(block);
        case 'table':
            return h('table', {}, block.rows.map(row =>
                h('tr', {}, row.cells.map(cell => h('td', {}, cell.blocks.map(block => renderBlock(block, lang)))))
            ));
        case 'list':
            return h(block.ordered ? 'ol' : 'ul', {}, block.items.map(item =>
                h('li', {}, item.blocks.map(block => renderBlock(block, lang)))
            ));

        case 'theorem':
            return Theorem(block, lang);

        case 'definition':
        case 'deep_dive':
        case 'proof':
        case 'example':
        case 'summary':
            return SimpleEnv(block, lang);

        case 'note':
            return h('p', block.body.map(block => renderBlock(block, lang)))

        case 'plot':
            return Plot(block);

        default: {
            const _exhaustive: never = block;
            return _exhaustive;
        }
    }
}

export function renderChunk(chunk: DBChunk, lang: i18n.Locale): HTMLElement {
    return h('div', { class: 'chunk-content' }, chunk.blocks.map(block => renderBlock(block, lang)));
}
