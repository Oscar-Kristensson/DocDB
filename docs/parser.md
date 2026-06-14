Pipeline

```
Source Text → Lexer → Token Stream → Parser → AST → Semantic Analysis → Code Generators
```


# Plan
From https://claude.ai/share/6a465c5c-526a-4b17-8d50-63c80b342a77
Pipeline Overview
```
Source Text → Lexer → Token Stream → Parser → AST → Semantic Analysis → Code Generators
```

## 1. Lexer (Tokenizer)
The lexer converts raw text into a flat stream of typed tokens. Since the syntax is Typst-inspired, you'll want to distinguish between content mode (prose) and code mode (expressions, function calls).
Key token types:


- Text — plain prose runs
- Hash (#) — entry point into code/markup mode
- Ident — function/variable names (#heading, #let)
- Delimiters — [, ], {, }, (, )
- Sigils — *bold*, _italic_, `code`
- Symbols — =, :, ,, @, #
- Ref — @label for cross-references (critical for the DB part)
- Newline / Whitespace — significant for block vs inline distinction


> **TBD:** The lexer should be lazy/streaming so large documents don't require full buffering.


## 2. Parser → AST
The parser builds a tree from the token stream. The AST should reflect the logical document structure, not the rendering target.
Core node types:
Document
```
├── Block
│   ├── Heading { level, body }
│   ├── Paragraph { inlines }
│   ├── CodeBlock { lang, content }
│   ├── List { ordered, items }
│   └── FuncCall { name, args, body }
├── Inline
│   ├── Text(String)
│   ├── Bold / Italic / Code
│   ├── Ref { target: Label }   ← cross-doc links
│   └── FuncCall { ... }
└── Metadata { key, value }     ← frontmatter / #set / #let
```

The FuncCall node is the extensibility point — it's how #figure[], #cite[], #link[] etc. are handled uniformly.

## 3. Semantic Analysis
Before emitting output, a semantic pass resolves:

- Labels & References — every @ref must resolve to a node ID in the DB
- Scope / Variables — #let x = ... bindings
- Metadata inheritance — #set rules that cascade down the tree
- Cross-document links — refs that point to other files in the DB get flagged with their target document ID

This is where the DB-awareness lives. The analyzer needs access to a symbol table of all known labels across the entire document corpus.

## 4. Code Generators (Backends)
The AST is walked by pluggable backends:
|Backend|Output   |
|-------|---------|
|DB backend |Serializes nodes to your custom folder/file structure |
|LaTeX backend |Emits .tex source|
|HTML backend | For the viewer framework |
|JSON/IR backend| Useful for debugging or interop|

Each backend implements a simple visit(node) → string/bytes interface. This keeps the parser and targets fully decoupled.

## 5. DB Backend (the main target)
Since the DB needs fast loading and interconnection, the output structure should:

- One file per document/node — named by a stable hash or slug
- Separate index files — mapping labels → file locations
- Inline metadata — each file stores its outgoing links so the viewer can build the graph without re-parsing
- Incremental compilation — only re-emit files whose source changed (compare content hash)

A good folder layout:
db/
  index.json          ← global label/ref map
  nodes/
    <id>.json         ← parsed node data + outgoing refs
  assets/
    <hash>.<ext>      ← images, attachments

Key Design Decisions to Make

- Error recovery — should the parser keep going after a syntax error (yes, for a knowledge base tool)?
- Incremental parsing — tree-sitter style re-parsing of changed ranges, important for a live editor later
- Plugin system — how do custom #functions get registered and evaluated?
- Evaluation vs. markup — how much of #let/#if/#for do you support (full scripting like Typst, or just declarative markup)?

The most consequential decision is how much of the code/scripting layer you implement — it defines the complexity ceiling of the whole compiler. Starting with pure markup + named function calls (no full expression evaluation) is a practical first milestone.