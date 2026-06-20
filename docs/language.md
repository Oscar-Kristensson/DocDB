# DocDB Language Documentation
This is the documentation for the language used in DocDB. The syntax is inspired by Typst syntax.


## Basic formatting
### Headings
Headings are written as `<heading level>[<content>]`, for example `h1[Heading documentation]`. The different levels of headings are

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
