const BASE = import.meta.env.BASE_URL;
const BASE_DB = `${BASE}db/`

export type Manifest = Record<string, string>; // label -> hash

export interface Block {
  type: 'heading' | 'paragraph' | 'code_block' | 'list' | 'func_call' | 'block_math';
  [key: string]: any;
}

export interface ResolvedDoc {
  blocks: Block[];
  symbol_table: Record<string, string>;
}

export async function loadManifest(): Promise<Manifest> {
  const res = await fetch(`${BASE_DB}manifest.json`);
  if (!res.ok) throw new Error('manifest fetch failed');
  return res.json();
}

export async function loadNode(book: string, hash: string): Promise<ResolvedDoc> {
  const res = await fetch(`${BASE_DB}books/${book}/chunks/${hash}.json`);
  if (!res.ok) throw new Error(`node ${hash} not found`);
  return res.json();
}

export function currentLabel(): string | null {
  // /#/getting-started -> "getting-started"
  return location.hash.replace(/^#\/?/, '') || null;
}