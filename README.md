# DocDB

A compiler for a lightweight markup language (syntax inspired by [Typst](https://typst.app)) that parses text into a structured AST and can render it to different output targets. The primary target is a custom folder structure that acts like a small database — optimized for fast loading and rich interlinking between documents — paired with a web app for navigating the database.

|Target         | Output    |
|---------------|-----------|
| HTML          |![Alt text for the image](docs/res/html.png)|
| Markdown      |![Alt text for the image](docs/res/md.png)|
| JSON          | Unavailable |

## Project Goals

This project has two major parts:

1. **The Compiler** — parses source text into an AST and generates output for various targets (e.g. LaTeX), with the main target being a custom on-disk "knowledge DB" format designed for speed and interconnection between notes/documents.
2. **The Reader/Framework** *(planned)* — a framework for reading the knowledge DB and rendering it as a web of interconnected documents, leaning on the `@reference` system to link content together.

Currently, this repository contains the **lexer and parser** for the compiler's front end.

## Status

🚧 **Early development.** The lexer and parser can tokenize and parse the core syntax below into an AST. Output generation (LaTeX, the knowledge DB format) and the reader framework do not exist yet. Some AST node types (`CodeBlock`, `List`, `BlockMath`) are defined but not yet produced by the parser.

## Architecture

```
source text  ──▶  lexer.rs  ──▶  Vec<Token>  ──▶  parser.rs  ──▶  ast::Document
```

- **`lexer.rs`** — Converts raw source text into a flat stream of `Token`s (`Hash`, `Ident`, `Text`, `Star`, `Underscore`, brackets, `At`, etc). Plain runs of text are read greedily until a syntactically meaningful character is hit; `\` escapes the next character.
- **`parser.rs`** — A hand-written recursive-descent parser that walks the token stream and builds an `ast::Document`. Tracks position with a simple cursor (`peek` / `advance` / `eat`) and reports errors with approximate line numbers and surrounding token context.
- **`ast.rs`** — Defines the tree: `Document` → `Block` (`Heading`, `Paragraph`, `FuncCall`, plus not-yet-parsed `CodeBlock`, `List`, `BlockMath`) → `Inline` (`Text`, `Bold`, `Italic`, `Ref`, `FuncCall`, plus not-yet-parsed `Code`, `InlineMath`).

## Syntax Overview

The syntax is inspired by Typst's `#function[content]` model.

### Headings

```
#h1[Top level heading]
#h2[Subheading]
...
#h6[Smallest heading]
#heading[Same as #h1]
```

### Paragraphs

Any text not starting a heading or function call becomes a paragraph. Paragraphs run until a blank line, a block-level `#`, or end of file.

```
This is a paragraph with *bold* and _italic_ text.
See also @introduction and @setup.
```

### Inline formatting

| Syntax           | Result                  |
|-------------------|--------------------------|
| `*bold*`          | **Bold** text            |
| `_italic_`        | *Italic* text            |
| `@label`          | A reference to another node, resolved in a later semantic pass |

### Function calls

Generic `#name(...)[...]` syntax, usable at block level or inline:

```
#note(type: warning)[This is *important*]
```

- The argument list `(key: value, ...)` is optional and currently supports only named string arguments.
- The body can be **multiple** bracketed blocks, e.g. `#figure[image.png][A caption]`, each becoming its own block inside `FuncCall.body`.
- A `#name` is treated as a heading only when `name` is one of `h1`–`h6` or `heading`; otherwise it's parsed as a generic function call.

### Escaping

Use `\` to escape a character that would otherwise have special meaning, e.g. `\#` or `\*`.

## Building & Testing
### Compiler
The compiler is a standard Rust (Cargo) project.

```bash
cargo build
cargo test
```

Each module ships with its own unit tests (see the `#[cfg(test)]` blocks in `lexer.rs` and `parser.rs`) covering tokenization, headings, bold/italic inlines, references, and function calls with arguments.

### Web
To run the website in the development mode
```bash
cd docdb-web
npx vitest run
npm run dev
```

Remember to install `KaTeX` and `Vite` which is required for the website to render math with the command below: 
```bash
npm install katex
npm install -D vite
```


Packaging the website is done using

```bash
cd docdb-web
npm run build
```


### Try it

`parser.rs` includes a `main()` demo that parses a small sample document and prints the resulting AST:

```rust
let source = r#"
#h1[Getting Started]
This is a paragraph with *bold* and _italic_ text.
See also @introduction and @setup.

#h2[Installation]
Run #code[cargo build] to compile.

#note(type: warning)[This is *important*]
"#;
```

## Repository Layout

```
├── lexer.rs    # Tokenizer: text -> Vec<Token>
├── parser.rs   # Recursive-descent parser: Vec<Token> -> ast::Document
└── ast.rs       # AST type definitions (Document, Block, Inline, FuncCall, ...)
```

## Roadmap

- [ ] Code block (`CodeBlock`) and inline code parsing
- [ ] List parsing (ordered / unordered)
- [ ] Math block / inline math parsing (`BlockMath`, `InlineMath`)
- [ ] Semantic pass to resolve `@label` references into `NodeId`s
- [ ] Knowledge DB writer (the primary compilation target)
- [ ] LaTeX output target
- [ ] Reader/rendering framework for browsing the interconnected DB

## Contributing

This project is in an exploratory stage and the syntax/AST are still subject to change. If you're hacking on the parser, the existing tests in `parser.rs` and `lexer.rs` are the best reference for expected behavior.
