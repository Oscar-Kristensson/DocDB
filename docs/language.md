# DocDB Language Documentation
This is the documentation for the language used in DocDB. The syntax is inspired by Typst syntax.


## Basic formatting
### Headings
Headings are written as `#<heading level>[<content>]` — note the leading `#`, which is required. For example: `#h1[Heading documentation]`. The different levels of headings are

| Syntax            | Result                    |
|-------------------|---------------------------|
| `h1`/`heading`    | The top level heading     |
| `h2`              | Subheading                |
| ...               | ...                       |
| `h6`              | The smallest heading      |

### Inline
| Syntax           | Result                  |
|-------------------|--------------------------|
| `*bold*`          | **Bold** text            |
| `_italic_`        | *Italic* text            |
| `@label`          | A reference to another node, resolved in a later semantic pass |

The characters `:`, `,`, `(`, `)`, `[`, and `]` may also appear as plain inline text outside of headings, function-call argument lists, and bracketed bodies — they don't need escaping in ordinary prose.

> **Not yet implemented:** the AST has nodes for inline code (`` `code` ``) and inline math (`$...$`), but the lexer doesn't currently tokenize backticks or `$` for this purpose, so neither is usable yet.

### Function calls

Generic `#name(...)[...]` syntax, usable at block level or inline:

```
#note(type: warning)[This is *important*]
```

- The argument list `(key: value, ...)` is optional and currently supports only named string arguments — no positional arguments and no non-string value types yet, despite the AST modeling `Int`, `Float`, `Bool`, and nested `Content` values.
- The body is optional. If present, it consists of one or more consecutive bracketed groups, e.g. `#figure[image.png][A caption]`. Each `[...]` group becomes its own block in `FuncCall.body` — currently always a `Paragraph` block containing that group's inline content.
- A `#name` is treated as a heading only when `name` is one of `h1`–`h6` or `heading`; otherwise it's parsed as a generic function call.

> **Not yet implemented:** Fenced code blocks (`Block::CodeBlock`), and block math (`Block::BlockMath`) all exist in the AST but have no corresponding lexer/parser support yet — there's currently no syntax that produces them.

### Escaping

Use `\` to escape a character that would otherwise have special meaning, e.g. `\#` or `\*`.




### Lists

Lists are written one item per line, with a leading marker:

| Marker | Result            |
|--------|-------------------|
| `-`    | Unordered list    |
| `+`    | Ordered list      |

```
- First item
- Second item
- Third item
```

- First item
- Second item
- Third item


A few rules to be aware of:

- The marker is only recognized at the **start of a line**. `-` and `+` appearing anywhere else (`a - b`, `1 + 1`) are read as ordinary inline text, not list markers.
- Each item runs for a single line — there's no continuation onto the next line within an item, and no blank-line paragraph inside an item the way there is for ordinary paragraphs.
- A list ends as soon as a line doesn't start with the matching marker. In particular, mixing markers (`-` followed by `+`) ends the first list and starts a second one immediately after — there's currently no way to mix ordered and unordered items in a single list. (maybe subject to change)
- An item's content is parsed as inline content, so `*bold*`, `_italic_`, `@label`, and `#func[...]` all work inside list items the same as in a paragraph.

> **Not yet implemented:** nesting (indented sub-lists) isn't supported — the lexer doesn't currently track indentation, so all list items are flat regardless of leading whitespace.