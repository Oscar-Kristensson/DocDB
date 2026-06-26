# Architecture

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
│  │   ast   │                │        │                                │
│  └────┬────┘                │        │                                │
│       ▼                     │        │                                │
│  output targets:            │        │                                │
│   • knowledge DB (primary)  │        │                                │
│   • LaTeX                   │        │                                │
└─────────────────────────────┘        └────────────────────────────────┘
        (this repo, in progress)              (not yet started)
```

Today, this repository implements only the **lexer** and **parser** stages of the compiler — the front end that turns source text into an AST. Everything downstream of the AST (output generation) and the entire reader framework are design targets, not implemented code.

## Why this shape

The syntax is deliberately Typst-like: `#function[content]` calls, light inline markup (`*bold*`, `_italic_`), and `@label` references. The reasoning:

- **Functions as the only extension point.** Rather than growing special syntax for every block type (tables, figures, callouts), new constructs are added as `#funcname(...)[...]` calls. The parser already treats any unrecognized `#name` as a generic `FuncCall` — headings are just the one name pattern (`h1`–`h6`, `heading`) that gets special-cased into its own AST node, everything else stays generic.
- **References as first-class.** `@label` is a dedicated token and AST node (not just styled text) because the whole point of the knowledge DB is the interconnection between documents — references need to be resolvable, not just decorative.
- **AST is the seam.** The lexer/parser only need to agree on one thing: what a *correct* document looks like as a tree. Everything past that — DB layout, LaTeX rendering, link resolution — is free to evolve independently because it only ever consumes `ast::Document`.

## Compiler pipeline (implemented)

```
source text  ──▶  lexer::tokenize  ──▶  Vec<Token>  ──▶  parser::parse  ──▶  ast::Document ──▶  parser::semantic ──▶  ast::Resolved_Document  
```

### 1. Lexer (`lexer.rs`)

A single-pass, character-by-character scanner (`Lexer { input: Vec<char>, pos: usize }`). It has no concept of blocks, nesting, or grammar — it just classifies characters into a flat `Vec<Token>`:

- **Structural tokens**: `Hash`, `LBracket`/`RBracket`, `LParen`/`RParen`, `LBrace`/`RBrace`, `Colon`, `Comma`, `Newline`.
- **Formatting tokens**: `Star` (bold), `Underscore` (italic), `Dollar` (math, reserved — not yet consumed by the parser).
- **Content tokens**: `Text(String)` (a run of plain text), `Ident(String)` (identifier following `#` or `@`), `At(String)` (a reference, with the label already captured).

Two design details worth knowing:

- **`#` eagerly looks ahead.** When the lexer sees `#` followed by an alphabetic character, it immediately reads the identifier too and emits `Hash` + `Ident("name")` as a pair, rather than leaving identifier-reading to the parser. This keeps the parser from having to special-case "is the next token text or an identifier" in heading/function position.
- **Backslash escaping happens in `read_text`.** A `\` inside plain text causes the next character to be consumed literally, bypassing whatever special meaning it would otherwise have (e.g. `\#` produces a literal `#` character inside a `Text` token rather than starting a new `Hash`/`Ident` pair).

The lexer is intentionally dumb about meaning — `[` and `]` are just tokens to it, not "this is a heading body." All structure comes from the parser.

### 2. Parser (`parser.rs`)

A hand-written **recursive-descent** parser (`Parser { tokens: Vec<Token>, pos: usize }`) with a simple cursor API (`peek`, `advance`, `eat`, `previous`). No parser-generator or grammar file is used — control flow in the code *is* the grammar.

Parsing happens at three nested levels:

- **Document level** (`parse_document`) — loops over top-level blocks until tokens run out, skipping blank lines between them.
- **Block level** (`parse_block`) — dispatches on the current token. A `Hash` followed by a heading-name (`h1`..`h6`, `heading`) becomes a `Heading`; any other `Hash` becomes a generic `FuncCall`; anything else starts a `Paragraph`, which runs inline-parsing until a blank line, a new block-level `#`, or EOF.
- **Inline level** (`parse_inline` / `parse_inlines` / `parse_until_token`) — handles text runs, `*bold*` and `_italic_` (both implemented via the shared `parse_until_token` helper so they don't duplicate logic), `@ref`, inline `#func[...]` calls, and several punctuation characters (`:`, `,`, `(`, `)`, `[`, `]`) that are otherwise meaningful only in argument-list position and fall back to literal text in inline position.

**Function calls are the most structurally interesting part.** `parse_func_call` handles the shared shape behind both headings-as-syntax-sugar and general extensions: an optional argument list `(key: value, ...)` via `parse_args`, followed by zero or more bracketed bodies via `parse_multiple_blocks`. Supporting *multiple* `[...]` bodies after one function call (e.g. `#figure[image][caption]`) is a deliberate design choice already reflected in `ast::FuncCall.body: Option<Vec<Block>>` — each bracketed group becomes its own block in that vector.

**Error handling is context-enriched but not recoverable.** `ParseError` carries a message string; when an error bubbles up to `parse_document`, it's annotated with the token index, an approximate line number (computed by counting `Newline` tokens up to the failure point), and the previous/current token for debugging. There's currently no error recovery — the first parse failure aborts the whole document.

### 3. AST (`ast.rs`)

The AST has two layers, mirroring how the parser thinks about content:

- **`Block`** — vertically-stacked content: `Heading`, `Paragraph`, `FuncCall`, and the not-yet-parsed `CodeBlock`, `List`, `BlockMath`.
- **`Inline`** — horizontally-flowing content within a block: `Text`, `Bold`, `Italic`, `Ref`, `FuncCall`, and the not-yet-parsed `Code`, `InlineMath`.

A few structural notes:

- **`FuncCall` is shared between both layers** (`Block::FuncCall` and `Inline::FuncCall` both wrap the same `ast::FuncCall` struct), since a function call like `#note(...)[...]` is syntactically identical whether it appears as a standalone block or embedded mid-paragraph.
- **`Ref.resolved: Option<NodeId>`** is deliberately left empty by the parser (`None`) — resolving a `@label` into a stable `NodeId` is explicitly deferred to a future semantic pass that has visibility across the whole knowledge DB, not just the current document. The parser only captures the raw label.
- **`NodeId(String)`** is the one piece of vocabulary shared with the (not-yet-built) knowledge DB: it's a stable identifier — content hash, slug, or UUID, left open — that the DB format will use to address nodes, and that reference resolution will eventually populate.
- **`Value::Content(Vec<Block>)`** anticipates function arguments that are themselves rich content (not just strings), though `parse_args` doesn't yet construct this variant — today, all argument values are parsed as `Value::Str`.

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
|   |   ├── chunks/             # contains the chunks of the document  
|   |   |   ├── chunk1.json
|   |   |   ├── chunk2.json
|   |   |   └── ...
|   |   └── info.json           # information about the book such as language
|   ├──  formulas/
|   └── ...
```


### Books
The contents of the book is split in to different chunks to be able to lazy load the website. The chunks are, at least for now, just JSON files that contains a part of the main array of blocks that makes up the document.






## What doesn't exist yet

Being explicit about this so the architecture doc doesn't overstate the system:

- **No code generation.** Nothing consumes `ast::Document` to produce LaTeX or the knowledge DB format. The AST is currently a terminal artifact.
- **No knowledge DB format.** The "fast-loading, interconnected" on-disk structure described in the project goals has no schema, file layout, or writer yet.
- **No semantic/resolution pass.** `Ref.resolved` is always `None`; there's no cross-document link resolution.
- **No reader framework.** The second major part of the project (rendering the DB as interconnected documents) hasn't been started.
- **Parser gaps vs. the AST.** `CodeBlock`, `List`, and `BlockMath` exist as AST nodes (and `BlockMath` even references `NodeId`, implying DB-integration was already being thought through) but `parse_block`/`parse_inline` never construct them — there's no lexer or parser support for fenced code, lists, or math syntax yet.

## Suggested reading order for new contributors

1. `lexer.rs` tests — see what tokens look like for simple inputs.
2. `parser.rs` tests — see what AST shapes simple inputs produce.
3. `parser.rs::parse_block` and `parse_func_call` — the core dispatch logic and the most structurally important function.
4. `ast.rs` — once the parsing logic makes sense, the tree shape it builds will be self-explanatory.