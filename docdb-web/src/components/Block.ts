import { type InlineNode, BlockNode, DBChunk } from "../db/ast";
import { BlockMathView } from "./Math";

// Adjust these imports/helpers as needed based on your project
declare function renderMath(content: string, isBlock: boolean): Node | string;
declare function renderFuncCall(block: any): HTMLElement;

export type Child = Node | string | null | undefined | Child[];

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

function renderInline(node: InlineNode): HTMLElement | string {
  switch (node.type) {
    case 'text': 
      return node.value;
    case 'bold': 
      return h('strong', {}, node.body.map(renderInline));
    case 'inline_math': 
      return h('span', { class: 'math-inline' }, [node.content]);
    case 'ref': 
      return h('a', { href: `#${node.resolved ?? node.label}` }, [node.label]);
    case 'concept':
      return h('span', { class: 'concept'}, ["Test"])
    default: {
      console.warn(`Node of type ${JSON.stringify(node)} is not supported`)
      const _exhaustive: never = node;
      return _exhaustive;
    }
  }
}

function renderBlock(block: BlockNode): HTMLElement {
  switch (block.type) {
    case 'heading':
      return h(`h${block.level}`, { id: block.id }, block.body.map(renderInline));
    case 'paragraph':
      return h('p', {}, block.body.map(renderInline));
    case 'block_math':
      return BlockMathView(block);
    case 'code_block':
      return h('pre', {}, [h('code', { class: `lang-${block.language}` }, [block.content])]);
    case 'image':
      return h('figure', {}, [
        h('img', { src: block.src }),
        block.caption ? h('figcaption', {}, [block.caption]) : null,
      ]);
    case 'func_call':
      return renderFuncCall(block);
    case 'table':
      return h('table', {}, block.rows.map(row =>
        h('tr', {}, row.cells.map(cell => h('td', {}, cell.blocks.map(renderBlock))))
      ));
    case 'list':
      return h(block.ordered ? 'ol' : 'ul', {}, block.items.map(item =>
        h('li', {}, item.blocks.map(renderBlock))
      ));

    case 'theorem':
        return h('div', { class: `admonition admonition-${block.type}`, id: block.id ?? undefined }, [
            block.title ? h('strong', { class: 'admonition-term' }, ["Test"]) : null,
        ])

    case 'definition':
        return h('div', { class: `admonition admonition-${block.type}`, id: block.id ?? undefined }, [
            block.term ? h('strong', { class: 'admonition-term' }, [block.term]) : null,
            block.content ? h('p', {}, [block.content]) : null,
        ]);

    default: {
      const _exhaustive: never = block;
      return _exhaustive;
    }
  }
}

export function renderChunk(chunk: DBChunk): HTMLElement {
  return h('div', { class: 'chunk-content' }, chunk.blocks.map(renderBlock));
}