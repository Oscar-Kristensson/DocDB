# DocDB

A compiler for a lightweight markup language (syntax inspired by [Typst](https://typst.app)) that parses text into a structured AST and can render it to different output targets. The primary target is a custom folder structure that acts like a small database — optimized for fast loading and rich interlinking between documents — paired with a web app for navigating the database.

|Target         | Output    |
|---------------|-----------|
| HTML          |![Alt text for the image](docs/res/html.png)|
| Markdown      |![Alt text for the image](docs/res/md.png)|
| JSON          | Unavailable |

## Project Goals

This project has two major parts:

1. **The Compiler** — parses source text into an AST and generates output for various targets (e.g. markdown, HTML, JSON, LaTeX), with the main target being a custom on-disk "knowledge DB" format designed for speed and interconnection between notes/documents.
2. **The Reader/Framework** — a framework for reading the knowledge DB and rendering it as a web of interconnected documents, leaning on the `@reference` system to link content together. (Will be moved to a different repo)

Currently, this repository contains the **lexer and parser** for the compiler's front end.

## Status

🚧 **Early development.** The lexer and parser can tokenize and parse the core syntax below into an AST. Some parts do not exist yet, such as the LaTeX output target and interlinked references. Furthermore some parts of the code are in need of code review and/or refactoring including: 

- The plot parser/target implementations
- The output generator should 
    - be merged under a similar API
    - have better handling of image dimensions 
    - further testing to find bugs
    - fix, finish and remove the experimental status on the typst target
- The parser module should be split into submodules since the individual files are becoming rather long
- The whole reader framework needs both code review and updating to support all features.

Additionally, since time to work on compilers is not abundant, the documentation is likely not going to be up-to-date. Instead, a more accurate specification of the project can be found in the tests in each file. Since it the project is in early development, expect syntax and structure to change.

## Architecture
### High-level architecture
The high-level structure of the compiler is slip into two parts:

- **Parser:** A crate which contains the functionallity to parse the source files into an abstract syntax tree (AST).
- **Generators:** A module containing functionallity to read the AST and generates the output string

There are also some helper modules:

- **cli:** Provides the entry point for the compilers cli interface
- **project:** The crate responsible for generating output files for a whole project. Currently, the project module only supports the folder database structure as output using the JSON output generator. 
- **wasm:** Currently unused module for reusing compiler functionallity in the web viewer (such as expression parsing)


### The parser pipeline
```
source text 
   ⬇
 lexer.rs
   ⬇ Vec<Token>
parser.rs
   ⬇ ast::Document 
lower_document
   ⬇
resolve (`semantic.rs`)
   ⬇ ast::ResolvedDocument
```


- **`ast.rs`** — Defines the tree: `Document` → `Block` (`Heading`, `Paragraph`, `FuncCall`, `CodeBlock`, `List`, `BlockMath` etc) → `Inline` (`Text`, `Bold`, `Italic`, `Ref`, `FuncCall`, `Code`, `InlineMath` etc).

- **`lexer.rs`** — Converts raw source text into a flat stream of `Token`s (`Hash`, `Ident`, `Text`, `Star`, `Underscore`, brackets, `At`, etc). Plain runs of text are read greedily until a syntactically meaningful character is hit; `\` escapes the next character.
- **`parser.rs`** — A hand-written recursive-descent parser that walks the token stream and builds an `ast::Document`. Tracks position with a simple cursor (`peek` / `advance` / `eat`) and reports errors with approximate line numbers and surrounding token context.
- **`lower`** - Converts function calls into ast symbols. Only specific function calls are lowered, others are passed as function calls to the generators. For example, the definitions, proofs and theorems are lowered to specific ast nodes here.
- **`semantic.rs`** - registers all nodes, generates id:s and labels to nodes, registers/validates function calls and resolves references. (Currently only supports references inside single document) 


## Syntax Overview
>[!Note]
> This section is currently being moved to [docs/language.md](docs/language.md) and might not be entirely up-to-date.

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
cargo run
cargo test
```

Each module ships with its own unit tests (see the `#[cfg(test)]` blocks in `lexer.rs` and `parser.rs`) covering tokenization, headings, bold/italic inlines, references, and function calls with arguments.

### Packaging
The compiler can be packaged using the `package.py` script

```bash
python scripts/package.py
```

and the output can be found in /dist/docdb-compiler. The compiler is verified to work on MacOS and Windows.


### Web
> [!NOTE]
> The web viewer is currently being migrated to a separate repo, possibly making this section obsolete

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


## Roadmap
A rough roadmap. Note that this is not ordered and is subject to change. A (?) signals that the feature is under consideration

- [x] Adding interactive graphs/canvas (experimental)
- [ ] Elements
    - [ ] Advanced code node with support for output
    - [ ] Scripting (?)
- [ ] Output targets
    - [x] typst (using mitex for math, experimental) 
    - [ ] LaTeX
    - [ ] pandoc (?)
    - [ ] epub (?)
    - [ ] bytes folder structure instead JSON
- [ ] Performance
    - [ ] Set up benchmarking
        - [ ] Criterion benchmarks for code
        - [X] Samply
        - [ ] Do a baseline measurement
    - [ ] Analyze the benchmarks
    - [ ] Actions
        - [ ] Consider refactoring the compiler to use Spans instead of owned Strings
- [ ] Add custom behavior for code documentation
- [ ] Automatically generated formula sheet 
- [ ] Links between chunks and books 
- [ ] (inprogress) Reader/rendering framework for browsing the interconnected DB (separate repo)
    - [ ] Update the caching of the books to be done using indexedDB or similar that build a "copy" of the DB on the users hardware. Icons, CSS, JS etc will still be cached using the service worker.

## Contributing
This project is in an exploratory stage and the syntax/AST are still subject to change. If you're hacking on the parser, the existing tests in `parser.rs` and `lexer.rs` are the best reference for expected behavior.
