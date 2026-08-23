// --- Inline Elements ---

export interface TextInline {
  type: "text";
  value: string;
}

export interface InlineMathInline {
  type: "inline_math";
  content: string;
}

export interface RefInline {
  type: "ref";
  label: string;
  resolved: string;
}

export interface BoldInline {
  type: "bold";
  body: InlineNode[];
}

export type InlineNode =
  | TextInline
  | InlineMathInline
  | RefInline
  | BoldInline;

// --- Block Elements ---

export interface HeadingBlock {
  type: "heading";
  id?: string;
  label?: string;
  level: number;
  body: InlineNode[];
}

export interface ParagraphBlock {
  type: "paragraph";
  body: InlineNode[];
}

export interface BlockMathBlock {
  type: "block_math";
  id?: string;
  label?: string;
  content: string;
}

export interface FuncArg {
  key: string;
  kind: string;
  value: { Str: string } | Record<string, unknown>;
}

export interface FuncCallBlock {
  type: "func_call";
  id?: string;
  name: string;
  args: FuncArg[];
  body: BlockNode[];
}

export interface CodeBlock {
  type: "code_block";
  language: string;
  content: string;
}

export interface TableCell {
  blocks: BlockNode[];
}

export interface TableRow {
  cells: TableCell[];
}

export interface TableBlock {
  type: "table";
  columns: number;
  header_rows: number;
  id?: string | null;
  label?: string | null;
  rows: TableRow[];
}

export interface ListItem {
  blocks: BlockNode[];
}

export interface ListBlock {
  type: "list";
  ordered: boolean;
  items: ListItem[];
}

export type BlockNode =
  | HeadingBlock
  | ParagraphBlock
  | BlockMathBlock
  | FuncCallBlock
  | CodeBlock
  | TableBlock
  | ListBlock;






























function isObject(data: unknown): data is Record<string, unknown> {
    return typeof data === "object" && data !== null;
}

// --- Inline Node Validators ---

export function isTextInline(data: unknown): data is TextInline {
    return isObject(data) && data.type === "text" && typeof data.value === "string";
}

export function isInlineMathInline(data: unknown): data is InlineMathInline {
    return isObject(data) && data.type === "inline_math" && typeof data.content === "string";
}

export function isRefInline(data: unknown): data is RefInline {
    return (
        isObject(data) &&
        data.type === "ref" &&
        typeof data.label === "string" &&
        typeof data.resolved === "string"
    );
}

export function isBoldInline(data: unknown): data is BoldInline {
    return (
        isObject(data) &&
        data.type === "bold" &&
        Array.isArray(data.body) &&
        data.body.every(isInlineNode)
    );
}

export function isInlineNode(data: unknown): data is InlineNode {
    return isTextInline(data) || isInlineMathInline(data) || isRefInline(data) || isBoldInline(data);
}

// --- Block Node Validators ---

export function isHeadingBlock(data: unknown): data is HeadingBlock {
    if (!isObject(data) || data.type !== "heading") return false;
    if (typeof data.level !== "number") return false;
    if (!Array.isArray(data.body) || !data.body.every(isInlineNode)) return false;
    if (data.id !== undefined && typeof data.id !== "string") return false;
    if (data.label !== undefined && typeof data.label !== "string") return false;
    return true;
}

export function isParagraphBlock(data: unknown): data is ParagraphBlock {
    return (
        isObject(data) &&
        data.type === "paragraph" &&
        Array.isArray(data.body) &&
        data.body.every(isInlineNode)
    );
}

export function isBlockMathBlock(data: unknown): data is BlockMathBlock {
    if (!isObject(data) || data.type !== "block_math") return false;
    if (typeof data.content !== "string") return false;
    if (data.id !== undefined && typeof data.id !== "string") return false;
    if (data.label !== undefined && typeof data.label !== "string") return false;
    return true;
}

export function isCodeBlock(data: unknown): data is CodeBlock {
    return (
        isObject(data) &&
        data.type === "code_block" &&
        typeof data.language === "string" &&
        typeof data.content === "string"
    );
}

export function isFuncArg(data: unknown): data is FuncArg {
    return (
        isObject(data) &&
        typeof data.key === "string" &&
        typeof data.kind === "string" &&
        isObject(data.value)
    );
}

export function isFuncCallBlock(data: unknown): data is FuncCallBlock {
    if (!isObject(data) || data.type !== "func_call") return false;
    if (typeof data.name !== "string") return false;
    if (data.id !== undefined && typeof data.id !== "string") return false;
    if (!Array.isArray(data.args) || !data.args.every(isFuncArg)) return false;
    return Array.isArray(data.body) && data.body.every(isBlockNode);
}

export function isTableCell(data: unknown): data is TableCell {
    return isObject(data) && Array.isArray(data.blocks) && data.blocks.every(isBlockNode);
}

export function isTableRow(data: unknown): data is TableRow {
    return isObject(data) && Array.isArray(data.cells) && data.cells.every(isTableCell);
}

export function isTableBlock(data: unknown): data is TableBlock {
    if (!isObject(data) || data.type !== "table") return false;
    if (typeof data.columns !== "number" || typeof data.header_rows !== "number") return false;
    if (data.id !== undefined && data.id !== null && typeof data.id !== "string") return false;
    if (data.label !== undefined && data.label !== null && typeof data.label !== "string") return false;
    return Array.isArray(data.rows) && data.rows.every(isTableRow);
}

export function isListItem(data: unknown): data is ListItem {
    return isObject(data) && Array.isArray(data.blocks) && data.blocks.every(isBlockNode);
}

export function isListBlock(data: unknown): data is ListBlock {
    return (
        isObject(data) &&
        data.type === "list" &&
        typeof data.ordered === "boolean" &&
        Array.isArray(data.items) &&
        data.items.every(isListItem)
    );
}

export function isBlockNode(data: unknown): data is BlockNode {
    if (!isObject(data) || typeof data.type !== "string") return false;
    switch (data.type) {
        case "heading": return isHeadingBlock(data);
        case "paragraph": return isParagraphBlock(data);
        case "block_math": return isBlockMathBlock(data);
        case "func_call": return isFuncCallBlock(data);
        case "code_block": return isCodeBlock(data);
        case "table": return isTableBlock(data);
        case "list": return isListBlock(data);
        default: return false;
    }
}
