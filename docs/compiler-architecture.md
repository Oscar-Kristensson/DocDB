# Compiler Architecture

## Overview

The project is split into two systems that don't yet talk to each other directly, but are designed around a shared artifact: the **knowledge DB**.

```
┌─────────────────────────────┐        ┌────────────────────────────────┐
│         COMPILER            │        │      READER FRAMEWORK          │
│                             │        │                                │
│  source text                │        │  knowledge DB                  │
│      │                      │        │      │                         │
│      ▼                      │        │      ▼                         │
│  ┌─────────┐                │        │  loads + indexes               │
│  │  lexer  │                │ writes │  documents, follows            │
│  └────┬────┘                │ ─────> │  @references between           │
│       ▼                     │        │  them                          │
│  ┌─────────┐                │        │      │                         │
│  │ parser  │                │        │      ▼                         │
│  └────┬────┘                │        │  renders as interconnected     │
│       ▼                     │        │  documents (web-like view)     │
│  ┌─────────┐                │        │                                │
│  │  lower  │                │        │                                │
│  └────┬────┘                │        │                                │
│       ▼                     │        │                                │
│  ┌─────────┐                │        │                                │
│  │semantic │                │        │                                │
│  └────┬────┘                │        │                                │
│       ▼                     │        │                                │
│  output targets:            │        │                                │
│   • knowledge DB (primary)  │        │                                │
│   • LaTeX                   │        │                                │
└─────────────────────────────┘        └────────────────────────────────┘
        (this repo, in progress)              (not yet started)
```

Today, this repository implements the **lexer**, **parser**, **lower**, and **semantic** stages of the compiler, plus a **JSON** output target. Everything downstream of the resolved AST beyond the JSON target (a LaTeX backend, the knowledge DB writer) and the entire reader framework are design targets, not implemented code.

## Why this shape

The syntax is deliberately Typst-like: `#function[content]` calls, light inline markup (`*bold*`, `_italic_`), and `@label` references. The reasoning:

- **Functions as the only extension point.** Rather than growing special syntax for every block type (tables, figures, callouts), new constructs are added as `#funcname(...)[...]` calls. The parser treats any `#name` it doesn't recognize as a generic `FuncCall` — headings are the one name pattern (`h1`–`h6`, `heading`) special-cased into their own AST node at parse time. Everything else — including tables — stays a generic `FuncCall` out of the parser, and gets its specific meaning assigned later by the **lowering pass**, not by growing more parser branches. See [Lowering](#3-lowering-lowerrs) below for why that split exists.
- **References as first-class.** `@label` is a dedicated token and AST node (not just styled text) because the whole point of the knowledge DB is the interconnection between documents — references need to be resolvable, not just decorative.
- **AST is the seam.** The lexer/parser only need to agree on one thing: what a *correct* document looks like as a tree. Everything past that — DB layout, LaTeX rendering, link resolution — is free to evolve independently because it only ever consumes `ast::Document`.

## Compiler pipeline (implemented)

```
source text ──▶ lexer::tokenize ──▶ Vec<Token> ──▶ parser::parse ──▶ ast::Document
             ──▶ lower::lower_document ──▶ ast::Document (specialized nodes)
             ──▶ semantic::resolve ──▶ ResolvedDocument
             ──▶ JsonGen::generate_pretty / generate_compact ──▶ JSON
```

### 1. Lexer (`lexer.rs`)

A single-pass, character-by-character scanner (`Lexer { input: Vec<char>, pos: usize }`). It has no concept of blocks, nesting, or grammar — it just classifies characters into a flat `Vec<Token>`:

- **Structural tokens**: `Hash`, `LBracket`/`RBracket`, `LParen`/`RParen`, `LBrace`/`RBrace`, `Colon`, `Comma`, `Newline`, `Indent(usize)`, `Dash`/`Plus` (list markers, recognized only at line start).
- **Formatting tokens**: `Star` (bold), `Underscore` (italic).
- **Content tokens**: `Text(String)` (a run of plain text), `Ident(String)` (identifier following `#` or `@`), `At(String)` (a reference, with the label already captured), `Math(ast::Math)` (inline or block math, distinguished by a doubled `$$`).

Three design details worth knowing:

- **`#` eagerly looks ahead.** When the lexer sees `#` followed by an alphabetic character, it immediately reads the identifier too and emits `Hash` + `Ident("name")` as a pair, rather than leaving identifier-reading to the parser. This keeps the parser from having to special-case "is the next token text or an identifier" in heading/function position.
- **Backslash escaping happens in `read_text`.** A `\` inside plain text causes the next character to be consumed literally, bypassing whatever special meaning it would otherwise have (e.g. `\#` produces a literal `#` character inside a `Text` token rather than starting a new `Hash`/`Ident` pair).
- **Indentation is tokenized unconditionally at line start**, even before the parser knows whether the line is a list item — `Indent(n)` is emitted for any run of leading spaces, and the parser (`peek_marker_at`) decides afterward whether it's meaningful.

The lexer is intentionally dumb about meaning — `[` and `]` are just tokens to it, not "this is a heading body." All structure comes from the parser.

### 2. Parser (`parser.rs`)

A hand-written **recursive-descent** parser (`Parser { tokens: Vec<Token>, pos: usize }`) with a simple cursor API (`peek`, `advance`, `eat`, `previous`). No parser-generator or grammar file is used — control flow in the code *is* the grammar.

Parsing happens at three nested levels:

- **Document level** (`parse_document`) — loops over top-level blocks until tokens run out, skipping blank lines between them.
- **Block level** (`parse_block`) — dispatches on the current token. A `Hash` followed by a heading-name (`h1`..`h6`, `heading`) becomes a `Heading`; any other `Hash` becomes a generic `FuncCall`; `Dash`/`Plus`/a leading `Indent` starts a `List`; block-level `Math` (the doubled-`$$` form) becomes `BlockMath`; anything else starts a `Paragraph`, which runs inline-parsing until a blank line, a new block-level `#`, or EOF.
- **Inline level** (`parse_inline` / `parse_inlines` / `parse_until_token`) — handles text runs, `*bold*` and `_italic_` (both implemented via the shared `parse_until_token` helper so they don't duplicate logic), `@ref`, inline `#func[...]` calls, inline math, and several punctuation characters (`:`, `,`, `(`, `)`, `[`, `]`) that are otherwise meaningful only in argument-list position and fall back to literal text in inline position.

**Function calls are the most structurally interesting part.** `parse_func_call` handles the shared shape behind headings-as-syntax-sugar and every other extension, deliberately including ones with document-specific meaning like tables: an optional argument list `(key: value, ...)` via `parse_args`, followed by zero or more bracketed bodies via `parse_multiple_blocks`. Supporting *multiple* `[...]` bodies after one function call (e.g. `#figure[image][caption]`, or `#table(columns: 3)[a][b][c][d][e][f]`) is a deliberate design choice already reflected in `ast::FuncCall.body: Option<Vec<Block>>` — each bracketed group becomes its own block in that vector. The parser makes no distinction between "table" and any other function name; that distinction is drawn later, by the lowering pass.

**Error handling is context-enriched but not recoverable.** `ParseError` carries a message string; when an error bubbles up to `parse_document`, it's annotated with the token index, an approximate line number (computed by counting `Newline` tokens up to the failure point), and the previous/current token for debugging. There's currently no error recovery — the first parse failure aborts the whole document.

### 3. Lowering (`lower.rs`)

Sits between the parser and `semantic::resolve`:

```
parse(src) ──▶ lower::lower_document(doc) ──▶ semantic::resolve(doc)
```

This is the point where a handful of function names stop being generic `FuncCall`s and get reshaped into their own specialized `Block` variant — currently just `#table`, rewritten into `Block::Table`.

**Why a separate pass instead of a parser special-case or generator-side interpretation.** Three options were on the table for how a construct like `#table` should get its real meaning:

1. Special-case it in the parser, the way headings already are.
2. Leave it as a generic `FuncCall` forever, and have every consumer (JSON, an eventual LaTeX backend) recognize `fc.name == "table"` and reinterpret `args`/`body` itself.
3. Keep the parser fully generic, but add a dedicated pass that recognizes and rewrites known function names before resolution.

Option 1 was rejected because every future special construct would mean another parser branch, working against the "functions are the only extension point" design goal above. Option 2 was rejected because it pushes the same chunking/validation logic (turn a flat cell list into rows, check the cell count divides evenly by `columns`) into every generator independently, with no single place a malformed table is caught. Option 3 — this pass — keeps the parser exactly as generic as before while still giving every downstream consumer a pre-validated node instead of an untyped one.

**What it does, concretely:** `lower_document` walks the tree (recursing into `FuncCall.body` and `List.items`, since a `#table` can appear nested inside either) looking for `FuncCall { name: "table", .. }`. For each one, it:

- reads the `columns` argument (required) and `header-rows` (optional, defaults to `0`) as integers, and `label` as a string;
- reshapes the flat `body: Vec<Block>` — one entry per `[...]` group the parser read — into `rows: Vec<Vec<Vec<Block>>>`, `columns` cells wide;
- validates that `columns > 0`, that the cell count divides evenly by `columns`, and that `header_rows` doesn't exceed the resulting row count;
- returns a `ParseError` (not a panic) on any violation, so a malformed table is reported the same way a syntax error is.

Anything that isn't a `#table` passes through unchanged. This pass intentionally does **not** assign `NodeId`s or register labels in the symbol table — that responsibility stays with `semantic::resolve`, the same as it already does for headings and other referenceable `FuncCall`s. `resolve` doesn't need to know how the table was assembled, only how to walk it — see below for exactly what it does (and doesn't yet do) with `Block::Table`.

Adding the *next* specialized construct (e.g. `#grid`, `#cite`) means adding a match arm in `lower_block`/a new `lower_*` function here — not touching the parser, and not adding a per-generator special case.

### 4. Semantic resolution (`semantic.rs`)

Where `NodeId`s get assigned, labels get registered, and `@ref`s get resolved. Implemented as a `Resolver` struct (`symbol_table`, `func_registry`, `errors`, `next_id`) driven through `resolve_document`, which runs two full tree passes over the (lowered) `Document` before handing back a `registry::ResolvedDocument { body, symbol_table, errors }`.

**Why two passes instead of one.** A single walk can't handle forward references — `@intro` appearing in a paragraph near the top of a document, referencing a `#h1[Intro]` defined further down, is completely normal in this syntax. So pass 1 (`collect_symbols`) walks the whole tree first, assigning every referenceable node a fresh `NodeId` and inserting `label -> NodeId` into `symbol_table`, before pass 2 (`resolve_refs`) walks it again to actually resolve `Ref`s and validate `FuncCall`s against that now-complete table.

**What gets registered in pass 1, and what doesn't:**

- `Heading` always gets an id and a label — either the explicit `label:` arg (slugified) or an auto-slug of its plain-text body (`slugify(plain_text(&h.body))`).
- `FuncCall` gets registered only if `maybe_register_func_call` finds it in `func_registry` *and* that function's signature marks it `referenceable` (e.g. `#figure`, not `#note`). Unknown function names are silently skipped here — that mismatch is reported as an error in pass 2 instead, so "unresolved ref" and "bad function" errors don't get tangled into one pass.
- `BlockMath` only gets an id/label if it already carries one (an explicit `<label>` from the lexer) — unlabeled equations stay anonymous rather than every equation cluttering the symbol table.
- `List` recurses into every item's blocks, since a heading or table can be nested inside a list item.
- **`Table` recurses into every cell's blocks (so a heading nested inside a table cell still gets registered) but does not currently register the table itself.** `table.label`/`table.id` are never read or inserted into `symbol_table` in `collect_symbols` today — a table has no way to be referenced by `@label` yet, even though `ast::Table` already carries a `label` and `id` field for exactly that purpose. This is the concrete remaining gap flagged under "What doesn't exist yet" below.
- `Paragraph`/`CodeBlock` carry nothing to register.

**Pass 2** resolves every `Ref` against the now-complete `symbol_table` (pushing an "unresolved reference" error, not aborting, if the label isn't found — errors accumulate rather than being fatal), and separately validates every `FuncCall` via `validate_func_call`: unknown function name, unknown/mistyped named arguments (with str→typed coercion — `"42"` satisfies an `Int` param), missing required arguments, and body-presence rules (`Required`/`Forbidden`/either) all become `SemanticError`s. `Table` in pass 2 mirrors pass 1's recursion — it walks into `rows[..][..]` so `@ref`s inside cells resolve correctly — but again touches nothing on the `Table` node itself.

**Errors are collected, not fatal.** Unlike parsing (first error aborts), `Resolver.errors: Vec<SemanticError>` accumulates every problem found across both passes, and `ResolvedDocument` is still returned with a usable (if partially unresolved) `body`. This is deliberate: a `ResolvedDocument` with three errors in it is more useful to a caller — and to `JsonGen`, which serializes `errors` alongside `blocks` — than only ever learning about the first one.

The signature/registry vocabulary this section leans on (`FuncSignature`, `referenceable`, `ValueType`, `BodyRequirement`, `SemanticError`) lives in `registry.rs`, not covered in detail here.

### 5. AST (`ast.rs`)

The AST has two layers, mirroring how the parser thinks about content:

- **`Block`** — vertically-stacked content: `Heading`, `Paragraph`, `List`, `FuncCall`, `BlockMath`, and `Table` (the last produced only by the lowering pass, never directly by the parser — see above). `CodeBlock` also exists as a variant but nothing in the lexer or parser currently constructs one.
- **`Inline`** — horizontally-flowing content within a block: `Text`, `Bold`, `Italic`, `Ref`, `FuncCall`, `InlineMath`, and the not-yet-parsed `Code`.

A few structural notes:

- **`FuncCall` is shared between both layers** (`Block::FuncCall` and `Inline::FuncCall` both wrap the same `ast::FuncCall` struct), since a function call like `#note(...)[...]` is syntactically identical whether it appears as a standalone block or embedded mid-paragraph. `Table` is deliberately *not* mirrored on the `Inline` side — the parser has no branch that produces a func call in inline position with table semantics, so lowering never needs to consider `Inline::FuncCall` for this rewrite (only `Block::FuncCall`).
- **`Table { columns, header_rows, rows, id, label }`** stores `rows` as `Vec<Vec<Vec<Block>>>` — row, then cell, then the (possibly multi-block) content of that cell — rather than a flat list, because by the time it exists the lowering pass has already validated the grid is rectangular. Nothing downstream needs to re-chunk it.
- **`Ref.resolved: Option<NodeId>`** is deliberately left empty by the parser (`None`) — resolving a `@label` into a stable `NodeId` is explicitly deferred to the semantic pass that has visibility across the whole knowledge DB, not just the current document. The parser only captures the raw label.
- **`NodeId(String)`** is the one piece of vocabulary shared with the (not-yet-built) knowledge DB: it's a stable identifier — content hash, slug, or UUID, left open — that the DB format will use to address nodes, and that reference resolution populates.
- **`Value::Content(Vec<Block>)`** anticipates function arguments that are themselves rich content (not just strings), though `parse_args` doesn't yet construct this variant for arbitrary content — today, `parse_args` resolves each value to `Value::Str` or, for numeric-looking values (needed by `columns`/`header-rows`), `Value::Int`.

## The database architecture
The database consists of multiple "books", which contains the information in a book-like style for a course, subject och similar. The books then have chapters, which in turn are split into chunks. The database also has the following components:

- Formula handbook (TBD) with sharable equations etc


```
database/
├── manifest.json               # version, root document list, generation timestamp
├── index/
│   ├── symbols.json            # label -> NodeId  (flat, whole-corpus)
│   └── backlinks.json          # NodeId -> [NodeId, ...] who references this node
├── books/
|   ├── example/
|   |   └── chunks/             # contains the chunks of the document  
|   |       ├── chunk1.json
|   |       ├── chunk2.json
|   |       └── ...
|   |
|   ├──  formulas/
|   └── ...
```


### Books
The contents of the book is split in to different chunks to be able to lazy load the website. The chunks are, at least for now, just JSON files that contains a part of the main array of blocks that makes up the document.




#### Manifest





## What doesn't exist yet

Being explicit about this so the architecture doc doesn't overstate the system:

- **No LaTeX generation, no knowledge DB writer.** `JsonGen` is the only implemented output target. Nothing yet consumes `ResolvedDocument` to produce LaTeX or the on-disk knowledge DB format described above.
- **No knowledge DB format.** The "fast-loading, interconnected" on-disk structure described in the project goals has no schema, file layout, or writer yet — only the shape sketched above.
- **No reader framework.** The second major part of the project (rendering the DB as interconnected documents) hasn't been started.
- **Tables can't be referenced by `@label` yet.** `semantic::resolve` already has `Block::Table` arms in both passes, but they only recurse into cell contents — `collect_symbols` never reads `table.label`/assigns `table.id` for the table node itself, so `#table(label: "results")[...]` followed by `@results` will report an unresolved reference today, even though `ast::Table` already has the fields to support it. Fixing this means adding a registration step to `collect_symbols`'s `Table` arm, the same as it already does for `Heading` and referenceable `FuncCall`s.
- **Only one specialized construct is lowered so far.** `lower.rs` currently rewrites `#table` and nothing else; every other function name (`#note`, `#figure`, `#link`, ...) still reaches `semantic::resolve` as a generic `FuncCall`.
- **`CodeBlock` and inline `Code` exist as AST nodes with no producer.** Neither the lexer nor the parser constructs fenced code blocks or inline code spans yet, despite the variants existing in `ast.rs`.

## Suggested reading order for new contributors

1. `lexer.rs` tests — see what tokens look like for simple inputs.
2. `parser.rs` tests — see what AST shapes simple inputs produce.
3. `parser.rs::parse_block` and `parse_func_call` — the core dispatch logic and the most structurally important function.
4. `ast.rs` — once the parsing logic makes sense, the tree shape it builds will be self-explanatory.
5. `lower.rs` — see how a generic `FuncCall` like `#table(...)` gets rewritten into a specialized `Block::Table` before resolution, and why that rewrite doesn't live in the parser.
6. `semantic.rs` — see how the two-pass `Resolver` turns labels/`@ref`s into stable `NodeId`s, and note the `Table` registration gap called out above before relying on `@ref`-to-table in any new code.