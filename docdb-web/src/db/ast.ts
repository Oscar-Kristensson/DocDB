import { z } from "zod";

// --- Shared helpers ---

const nullableStr = z.string().nullable().optional();

// --- Inline Elements ---

const TextInline = z.object({
  type: z.literal("text"),
  value: z.string(),
});

const InlineMathInline = z.object({
  type: z.literal("inline_math"),
  content: z.string(),
});

const RefInline = z.object({
  type: z.literal("ref"),
  label: z.string(),
  resolved: z.string(),
});

const ConceptInline = z.object({
  type: z.literal("concept"),
  body: z.string(),
  id: nullableStr,
});

// BoldInline contains InlineNode -> recursive, needs z.lazy
const BoldInline: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.literal("bold"),
    body: z.array(InlineNode),
  })
);

// Recursive union -> use z.union (discriminatedUnion doesn't play well with z.lazy at the union level)
export const InlineNode: z.ZodType<any> = z.lazy(() =>
  z.union([TextInline, InlineMathInline, RefInline, BoldInline, ConceptInline])
);

export type TextInlineT = z.infer<typeof TextInline>;
export type InlineMathInlineT = z.infer<typeof InlineMathInline>;
export type RefInlineT = z.infer<typeof RefInline>;
export type ConceptInline = z.infer<typeof ConceptInline>;
export type BoldInlineT = { type: "bold"; body: InlineNode[] };
export type InlineNode =
  | TextInlineT
  | InlineMathInlineT
  | RefInlineT
  | ConceptInline
  | BoldInlineT;

// --- Block Elements ---

const HeadingBlock = z.object({
  type: z.literal("heading"),
  id: nullableStr,
  label: nullableStr,
  level: z.number(),
  body: z.array(InlineNode),
});

const ParagraphBlock = z.object({
  type: z.literal("paragraph"),
  body: z.array(InlineNode),
});

const BlockMathBlock = z.object({
  type: z.literal("block_math"),
  id: nullableStr,
  label: nullableStr,
  content: z.string(),
});

const CodeBlock = z.object({
  type: z.literal("code_block"),
  language: z.string(),
  content: z.string(),
});

const FuncArg = z.object({
  key: z.string(),
  kind: z.string(),
  value: z.record(z.string(), z.unknown()),
});

// FuncCallBlock contains BlockNode[] -> recursive
const FuncCallBlock: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.literal("func_call"),
    id: nullableStr,
    name: z.string(),
    args: z.array(FuncArg),
    body: z.array(BlockNode),
  })
);

const TableCell: z.ZodType<any> = z.lazy(() =>
  z.object({ blocks: z.array(BlockNode) })
);

const TableRow = z.object({ cells: z.array(TableCell) });

const TableBlock: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.literal("table"),
    columns: z.number(),
    header_rows: z.number(),
    id: nullableStr,
    label: nullableStr,
    rows: z.array(TableRow),
  })
);

const ListItem: z.ZodType<any> = z.lazy(() =>
  z.object({ blocks: z.array(BlockNode) })
);

const ListBlock: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.literal("list"),
    ordered: z.boolean(),
    items: z.array(ListItem),
  })
);

const ImageBlock = z.object({
  type: z.literal("image"),
  src: z.string(),
  caption: nullableStr,
  id: nullableStr,
  label: nullableStr,
  height: z.int().nullish(),
});

// --- Environments (mirrors Rust EnvCommon) ---

export const TheoremKind = z.enum([
  "theorem", "lemma", "corollary", "proposition", "claim",
]);
export type TheoremKind = z.infer<typeof TheoremKind>;

// Fields shared by every environment (EnvCommon minus the flattened `t`).
// It's a function so BlockNode is only referenced lazily (it's defined below).
const envCommon = () => ({
  id: nullableStr,
  label: nullableStr,
  title: z.array(InlineNode).nullable().optional(), // Option<Vec<Inline>>
  body: z.array(BlockNode),
});

// Environments with no extra data: EnvType unit variants
export const SIMPLE_ENV_TYPES = ["definition", "deep_dive", "example", "summary"] as const;

const SimpleEnvBlock: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.enum(SIMPLE_ENV_TYPES),
    ...envCommon(),
  })
);

// EnvType::Theorem(Theorem): adds `kind`
const TheoremBlock: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.literal("theorem"),
    kind: TheoremKind,
    ...envCommon(),
  })
);

// Definition block: the type that was missing and broke validation on the
// "Elkrets" chunk. Shape currently mirrors what's actually seen in data
// (a block_math-shaped node tagged as "definition") - tighten this once the
// upstream generator is fixed to emit a real term/definition shape.
/*const DefinitionBlock = z.object({
  type: z.literal("definition"),
  id: nullableStr,
  label: nullableStr,
  term: nullableStr,
  content: z.string().optional(),
});*/

// Recursive union -> use z.union, not discriminatedUnion (see note below)
export const BlockNode: z.ZodType<any> = z.lazy(() =>
  z.union([
    HeadingBlock, ParagraphBlock, BlockMathBlock, FuncCallBlock, CodeBlock,
    TableBlock, ListBlock, ImageBlock, TheoremBlock, SimpleEnvBlock,
  ])
);

export const DBChunk = z.object({
  blocks: z.array(BlockNode),
  index: z.number(),
});

// --- Derived TS types (no more hand-written interfaces to keep in sync) ---

export type HeadingBlockT = z.infer<typeof HeadingBlock>;
export type ParagraphBlockT = z.infer<typeof ParagraphBlock>;
export type BlockMathBlockT = z.infer<typeof BlockMathBlock>;
export type CodeBlockT = z.infer<typeof CodeBlock>;
export type FuncArgT = z.infer<typeof FuncArg>;
export type TableCellT = { blocks: BlockNode[] };
export type TableRowT = { cells: TableCellT[] };
export type TableBlockT = {
  type: "table";
  columns: number;
  header_rows: number;
  id?: string | null;
  label?: string | null;
  rows: TableRowT[];
};
export type ListItemT = { blocks: BlockNode[] };
export type ListBlockT = { type: "list"; ordered: boolean; items: ListItemT[] };
export type ImageBlockT = z.infer<typeof ImageBlock>;

export type EnvCommonT = {
  id?: string | null;
  label?: string | null;
  title?: InlineNode[] | null;
  body: BlockNode[];
};
export type TheoremBlockT = EnvCommonT & { type: "theorem"; kind: TheoremKind };
export type SimpleEnvBlockT = EnvCommonT & { type: (typeof SIMPLE_ENV_TYPES)[number] };
export type EnvBlockT = TheoremBlockT | SimpleEnvBlockT;

export type FuncCallBlockT = {
  type: "func_call";
  id?: string | null;
  name: string;
  args: FuncArgT[];
  body: BlockNode[];
};

export type BlockNode =
  | HeadingBlockT
  | ParagraphBlockT
  | BlockMathBlockT
  | FuncCallBlockT
  | CodeBlockT
  | TableBlockT
  | ListBlockT
  | ImageBlockT
  | TheoremBlockT
  | SimpleEnvBlockT;

export type DBChunk = z.infer<typeof DBChunk>;

// --- Validation entry point ---

export interface ChunkValidationResult {
  ok: boolean;
  data?: DBChunk;
  errors?: { path: string; message: string }[];
}

/**
 * Validates a raw parsed-JSON value against the DBChunk schema.
 * Replaces the old boolean isDBChunk() guard - use this instead, since it
 * reports exactly which block/path failed and why, rather than a flat
 * "is not valid" with no further information.
 */
export function validateChunk(json: unknown): ChunkValidationResult {
    const result = DBChunk.safeParse(json);

    if (result.success) {
        return { ok: true, data: result.data };
    }

    console.log(result.error?.issues);


    return {
        ok: false,
        errors: result.error.issues.map((issue) => ({
              path: issue.path.join("."),
              message: issue.message,
        })),
    };
}

/**
 * Boolean convenience wrapper, kept for call sites that only need a
 * yes/no answer (e.g. quick guards). Prefer validateChunk() when you
 * want to know *why* something failed.
 */
export function isDBChunk(data: unknown): data is DBChunk {
  return DBChunk.safeParse(data).success;
}
