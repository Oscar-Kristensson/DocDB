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

const InlineCodeInline = z.object({
  type: z.literal("inline_code"),
  value: z.string(),
});

// `resolved` is null for unresolved refs (see ResolvedDocument.errors)
const RefInline = z.object({
  type: z.literal("ref"),
  label: z.string(),
  resolved: z.string().nullable(),
});

const ConceptInline = z.object({
  type: z.literal("concept"),
  body: z.string(),
  id: nullableStr,
});

const BoldInline: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.literal("bold"),
    body: z.array(InlineNode),
  })
);

const ItalicInline: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.literal("italic"),
    body: z.array(InlineNode),
  })
);

// Inline func calls are emitted by Rust (Inline::FuncCall) with the same shape as block ones.
const InlineFuncCall: z.ZodType<any> = z.lazy(() => FuncCallBlock);

export const InlineNode: z.ZodType<any> = z.lazy(() =>
  z.union([
    TextInline, InlineMathInline, InlineCodeInline, RefInline,
    BoldInline, ItalicInline, ConceptInline, InlineFuncCall,
  ])
);

export type TextInlineT = z.infer<typeof TextInline>;
export type InlineMathInlineT = z.infer<typeof InlineMathInline>;
export type InlineCodeInlineT = z.infer<typeof InlineCodeInline>;
export type RefInlineT = z.infer<typeof RefInline>;
export type ConceptInline = z.infer<typeof ConceptInline>;
export type BoldInlineT = { type: "bold"; body: InlineNode[] };
export type ItalicInlineT = { type: "italic"; body: InlineNode[] };
export type InlineNode =
  | TextInlineT
  | InlineMathInlineT
  | InlineCodeInlineT
  | RefInlineT
  | ConceptInline
  | BoldInlineT
  | ItalicInlineT
  | FuncCallBlockT;

// --- Plot: expression tree (mirrors Rust ExprTree serialization) ---

export type ExprNodeT =
  | { op: "num"; value: number }
  | { op: "var"; name: string }
  | { op: "unary"; operator: string; arg: ExprNodeT }
  | { op: "bin"; operator: string; left: ExprNodeT; right: ExprNodeT }
  | { op: "call"; name: string; args: ExprNodeT[] };

export const ExprNode: z.ZodType<ExprNodeT> = z.lazy(() =>
  z.union([
    z.object({ op: z.literal("num"), value: z.number() }),
    z.object({ op: z.literal("var"), name: z.string() }),
    z.object({ op: z.literal("unary"), operator: z.string(), arg: ExprNode }),
    z.object({ op: z.literal("bin"), operator: z.string(), left: ExprNode, right: ExprNode }),
    z.object({ op: z.literal("call"), name: z.string(), args: z.array(ExprNode) }),
  ])
);

// --- Plot: styling / axes / params ---

const Range = z.tuple([z.number(), z.number()]);

// Unset style fields are omitted by the Rust side -> optional (not nullable)
const Style = z.object({
  color: z.string().optional(),
  width: z.number().optional(),
  dash: z.enum(["dashed", "dotted"]).optional(), // absent = solid
  opacity: z.number().optional(),
  fill: z.enum(["to_self", "to_axis", "to_previous"]).optional(),
  marker: z.enum(["circle", "square", "cross", "triangle"]).optional(),
  legend: z.string().optional(),
});

const Axis = z.object({
  min: z.number().nullable().optional(),
  max: z.number().nullable().optional(),
  label: z.string().nullable().optional(),
  log: z.boolean(),
});

const PlotParam = z.object({
  name: z.string(),
  min: z.number(),
  max: z.number(),
  default: z.number(),
});

const Series = z.discriminatedUnion("kind", [
  z.object({
    kind: z.literal("function"),
    expr: ExprNode, expr_str: z.string(),
    domain: Range.nullable().optional(),
    style: Style,
  }),
  z.object({
    kind: z.literal("parametric"),
    x: ExprNode, y: ExprNode, x_str: z.string(), y_str: z.string(),
    t: Range, style: Style,
  }),
  z.object({
    kind: z.literal("points"),
    points: z.array(Range),
    style: Style,
  }),
  z.object({
    kind: z.literal("surface"),
    expr: ExprNode, expr_str: z.string(),
    x: Range, y: Range, style: Style,
  }),
  z.object({
    kind: z.literal("param_surface"),
    x: ExprNode, y: ExprNode, z: ExprNode,
    x_str: z.string(), y_str: z.string(), z_str: z.string(),
    u: Range, v: Range, style: Style,
  }),
  z.object({
    kind: z.literal("curve3d"),
    x: ExprNode, y: ExprNode, z: ExprNode,
    x_str: z.string(), y_str: z.string(), z_str: z.string(),
    t: Range, style: Style,
  }),
  z.object({
    kind: z.literal("vector"),
    x: ExprNode, y: ExprNode, dx: ExprNode, dy: ExprNode,
    x_str: z.string(), y_str: z.string(), dx_str: z.string(), dy_str: z.string(),
    style: Style,
  }),
  z.object({
    kind: z.literal("vector3d"),
    x: ExprNode, y: ExprNode, z: ExprNode,
    dx: ExprNode, dy: ExprNode, dz: ExprNode,
    x_str: z.string(), y_str: z.string(), z_str: z.string(),
    dx_str: z.string(), dy_str: z.string(), dz_str: z.string(),
    style: Style,
  }),
  z.object({
    kind: z.literal("vector_field"),
    dx: ExprNode, dy: ExprNode, dx_str: z.string(), dy_str: z.string(),
    x: Range, y: Range, nx: z.number(), ny: z.number(),
    scale: z.number().nullable().optional(),
    style: Style,
  }),
  z.object({
    kind: z.literal("vector_field3d"),
    dx: ExprNode, dy: ExprNode, dz: ExprNode,
    dx_str: z.string(), dy_str: z.string(), dz_str: z.string(),
    x: Range, y: Range, z: Range,
    nx: z.number(), ny: z.number(), nz: z.number(),
    scale: z.number().nullable().optional(),
    style: Style,
  }),
]);

const PlotBlock = z.object({
  type: z.literal("plot"),
  dim: z.number(), // 2 | 3
  x: Axis,
  y: Axis,
  z: Axis.nullable(), // null when dim == 2
  series: z.array(Series),
  params: z.array(PlotParam),
  caption: nullableStr,
  height: z.int().nullish(),
  id: nullableStr,
  label: nullableStr,
});

export type StyleT = z.infer<typeof Style>;
export type AxisT = z.infer<typeof Axis>;
export type PlotParamT = z.infer<typeof PlotParam>;
export type SeriesT = z.infer<typeof Series>;
export type SeriesOf<K extends SeriesT["kind"]> = Extract<SeriesT, { kind: K }>;
export type PlotBlockT = z.infer<typeof PlotBlock>;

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
  language: nullableStr, // Rust: Option<String>
  content: z.string(),
});

const FuncArg = z.object({
  key: z.string().optional(), // absent for positional args
  kind: z.string(),
  value: z.record(z.string(), z.unknown()),
});

// Rust emits `bodies: Option<Vec<Vec<Block>>>` (was `body: Block[]`)
const FuncCallBlock: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.literal("func_call"),
    id: nullableStr,
    name: z.string(),
    args: z.array(FuncArg),
    bodies: z.array(z.array(BlockNode)).nullable().optional(),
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

const NoteBlock: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.literal("note"),
    title: nullableStr,
    body: z.array(BlockNode),
  })
);

// --- Environments (mirrors Rust EnvCommon) ---

export const TheoremKind = z.enum([
  "theorem", "lemma", "corollary", "proposition", "claim",
]);
export type TheoremKind = z.infer<typeof TheoremKind>;

const envCommon = () => ({
  id: nullableStr,
  label: nullableStr,
  title: z.array(InlineNode).nullable().optional(),
  body: z.array(BlockNode),
});

export const SIMPLE_ENV_TYPES = ["definition", "deep_dive", "example", "summary", "proof"] as const;

const SimpleEnvBlock: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.enum(SIMPLE_ENV_TYPES),
    ...envCommon(),
  })
);

const TheoremBlock: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.literal("theorem"),
    kind: TheoremKind,
    ...envCommon(),
  })
);

// EnvType::Proof(Proof { of }): `of` is a ref inline or null
const ProofBlock: z.ZodType<any> = z.lazy(() =>
  z.object({
    type: z.literal("proof"),
    of: RefInline.nullable().optional(),
    ...envCommon(),
  })
);

export const BlockNode: z.ZodType<any> = z.lazy(() =>
  z.union([
    HeadingBlock, ParagraphBlock, BlockMathBlock, FuncCallBlock, CodeBlock,
    TableBlock, ListBlock, ImageBlock, TheoremBlock, ProofBlock, SimpleEnvBlock,
    NoteBlock, PlotBlock,
  ])
);

export const DBChunk = z.object({
  blocks: z.array(BlockNode),
  index: z.number(),
});

// --- Derived TS types ---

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
export type NoteBlockT = {
  type: "note";
  title?: string | null;
  body: BlockNode[];
};

export type EnvCommonT = {
  id?: string | null;
  label?: string | null;
  title?: InlineNode[] | null;
  body: BlockNode[];
};
export type TheoremBlockT = EnvCommonT & { type: "theorem"; kind: TheoremKind };
export type ProofBlockT = EnvCommonT & { type: "proof"; of?: RefInlineT | null };
export type SimpleEnvBlockT = EnvCommonT & { type: (typeof SIMPLE_ENV_TYPES)[number] };
export type EnvBlockT = TheoremBlockT | ProofBlockT | SimpleEnvBlockT;

export type FuncCallBlockT = {
  type: "func_call";
  id?: string | null;
  name: string;
  args: FuncArgT[];
  bodies?: BlockNode[][] | null;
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
  | ProofBlockT
  | SimpleEnvBlockT
  | NoteBlockT
  | PlotBlockT;

export type DBChunk = z.infer<typeof DBChunk>;

// --- Validation entry point ---

export interface ChunkValidationResult {
  ok: boolean;
  data?: DBChunk;
  errors?: { path: string; message: string }[];
}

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

export function isDBChunk(data: unknown): data is DBChunk {
  return DBChunk.safeParse(data).success;
}
