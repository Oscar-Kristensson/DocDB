use crate::ast;
pub mod helpers;
pub mod plot;

// ─────────────────────────────────────────────────────────────────────────────
// Lowering pass
// ─────────────────────────────────────────────────────────────────────────────
//
// Sits between `parser::parse` and `semantic::resolve` in the pipeline:
//
//     parse(src) -> lower::lower_document(doc) -> semantic::resolve(doc)
//
// The parser stays completely generic: `#table(columns: 3)[a][b][c][d][e][f]`
// comes out of `parse_func_call` as an ordinary
// `FuncCall { name: "table", args, body: Some(vec![Paragraph(a), ...]) }`,
// no different from any other function call with multiple bracket groups.
// This pass is the one place that knows `"table"` is special: it walks the
// tree, recognises `FuncCall`s by name, and rewrites them into a proper
// `Block::Table` with validated, rectangular `rows`.
//
// Doing this here rather than in the parser or in each generator means:
//   * the parser doesn't grow a special-cased branch per function name
//   * malformed tables (bad cell count, missing `columns`) are caught once,
//     in one place, with a real `ParseError` — not per-generator at emit time
//   * every consumer downstream (JsonGen, a future LaTeX backend,
//     semantic::resolve itself) gets a `Table` node whose rows are already
//     guaranteed to be `columns` wide; nobody re-chunks or re-validates
//   * adding the next special function (`grid`, `cite`, ...) is a new match
//     arm here, not a new parser branch and not a new resolve special-case
//
// This pass does NOT assign `NodeId`s or register labels in a symbol table —
// that's still `semantic::resolve`'s job, same as it already does for
// `Heading` and referenceable `FuncCall`s. `resolve` will need a `Block::Table`
// arm alongside those to decide the table is referenceable and recurse into
// `rows[..][..]` when resolving `@refs`, but it doesn't need to know anything
// about *how* the table got built.

/// Lowers every `#table(...)` func call anywhere in the document (top level,
/// inside list items, inside other func call bodies) into `Block::Table`.
/// Everything else passes through unchanged.
///
/// Returns an error rather than panicking if a `#table` is malformed, so a
/// single bad table doesn't take down the whole lowering pass silently —
/// the caller gets a `ParseError` it can report the same way parse errors
/// are reported today.
pub fn lower_document(doc: ast::Document) -> Result<ast::Document, ast::ParseError> {
    let body = doc
        .body
        .into_iter()
        .map(lower_block)
        .collect::<Result<_, _>>()?;
    Ok(ast::Document { body })
}

fn lower_bodies(bodies: Vec<Vec<ast::Block>>) -> Result<Vec<Vec<ast::Block>>, ast::ParseError> {
    bodies.into_iter().map(lower_blocks).collect()
}

fn lower_blocks(blocks: Vec<ast::Block>) -> Result<Vec<ast::Block>, ast::ParseError> {
    blocks.into_iter().map(lower_block).collect()
}

fn lower_block(block: ast::Block) -> Result<ast::Block, ast::ParseError> {
    match block {
        ast::Block::FuncCall(fc) => lower_func_call(fc),

        ast::Block::List(ast::List { ordered, items }) => {
            let items = items
                .into_iter()
                .map(lower_blocks)
                .collect::<Result<_, _>>()?;
            Ok(ast::Block::List(ast::List { ordered, items }))
        }

        ast::Block::Paragraph(inlines) => Ok(ast::Block::Paragraph(lower_inlines(inlines)?)),

        ast::Block::Heading(h) => Ok(ast::Block::Heading(ast::Heading {
            body: lower_inlines(h.body)?,
            ..h
        })),

        other => Ok(other),
    }
}

fn lower_func_call(mut fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    // Lower children first, so every lower_xxx below sees an already-lowered body.
    // If future functions do need to have the raw content, add an exception list
    // above this

    fc.bodies = match fc.bodies.take() {
        Some(b) => Some(lower_bodies(b)?),
        None => None,
    };

    match fc.name.0.as_str() {
        "table" => lower_table(fc),
        "figure_img" => lower_figure_img(fc),
        "theorem" => lower_theorem(fc),
        "proof" => lower_proof(fc),
        "note" => lower_note(fc),
        "list" => lower_list_func(fc),
        "plot" => plot::lower_plot(fc),
        "example" | "deep_dive" | "definition" | "summary" => lower_generic_env(fc),

        "concept" => {
            let inline = lower_concept(fc)?;
            Ok(ast::Block::Paragraph(vec![inline]))
        }
        _ => Ok(ast::Block::FuncCall(fc)),
    }
}

/// Reshapes a `#table` FuncCall's flat `body: Vec<Block>` (one entry per
/// `[...]` group the parser read) into `columns`-wide rows, validating the
/// `columns` argument exists and the cell count divides evenly.
fn lower_table(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    let columns = helpers::find_uint_arg(&fc.args, "columns")
        .map_err(|_| ast::ParseError::new("columns must be non negative"))?
        .ok_or_else(|| ast::ParseError::new("#table requires a numeric 'columns' argument"))?;

    if columns <= 0 {
        return Err(ast::ParseError::new(
            "#table 'columns' must be greater than 0",
        ));
    }

    let header_rows = helpers::find_uint_arg(&fc.args, "header-rows")
        .map_err(|_| ast::ParseError::new("header_rows must be non negative"))?
        .unwrap_or(0);

    let label = helpers::find_ident_arg(&fc.args, "label");

    // Each entry in `cells` came from one `[...]` group in the source and
    // may itself contain more than one block (e.g. a paragraph followed by
    // a nested list) — lower those too before chunking into rows, so a
    // #table nested inside a cell nested inside another #table still gets
    // lowered.

    let cells: Vec<Vec<ast::Block>> = match fc.bodies {
        Some(b) => b,
        None => return Err(ast::ParseError::new("#table must take in content blocks")),
    };

    if cells.is_empty() {
        return Err(ast::ParseError::new("#table has no cells"));
    }
    if cells.len() % columns != 0 {
        return Err(ast::ParseError::new(format!(
            "#table has {} cell(s), which does not divide evenly into columns={}",
            cells.len(),
            columns
        )));
    }

    let rows: Vec<Vec<Vec<ast::Block>>> = cells.chunks(columns).map(|row| row.to_vec()).collect();

    if header_rows > rows.len() {
        return Err(ast::ParseError::new(format!(
            "#table 'header-rows' ({}) exceeds the number of rows ({})",
            header_rows,
            rows.len()
        )));
    }

    Ok(ast::Block::Table(ast::Table {
        columns,
        header_rows,
        rows,
        id: None,
        label,
    }))
}

/// Lowers a `#figure_img(src: "...", caption: "...")` FuncCall into
/// `Block::Image`. Unlike `#table`, `figure_img` takes no body at all (see
/// `requires_body: BodyRequirement::Forbidden` in the registry), so there's
/// no `Vec<Block>` to reshape or recurse into — just two optional string
/// args to lift out. We still reject a body here explicitly: once this is
/// an `Image` node rather than a `FuncCall`, `semantic::validate_func_call`
/// never runs against it again, so this is the only place left that can
/// catch `#figure_img(src: "x")[oops]`.
fn lower_figure_img(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    if fc.bodies.is_some() {
        return Err(ast::ParseError::new("#figure_img does not take a body"));
    }

    let src = helpers::find_str_arg(&fc.args, "src")
        .ok_or_else(|| ast::ParseError::new("#figure_img requires a 'src' argument"))?;
    let caption = helpers::find_str_arg(&fc.args, "caption");
    let label = helpers::find_ident_arg(&fc.args, "label");
    let height = helpers::find_uint_arg(&fc.args, "height")
        .map_err(|_| ast::ParseError::new("height must be non negative"))?;

    Ok(ast::Block::Image(ast::Image {
        src,
        caption,
        id: None,
        label,
        height,
    }))
}

/// Parses a `kind` argument value into a `TheoremKind`. Case-insensitive
/// since args come through as free-form `Value::Str` (see `parse_args`),
/// so there's no lexer-level guarantee about casing the way there is for
/// `"h1".."h6"` in `parse_heading`.
fn parse_theorem_kind(s: &str) -> Result<ast::TheoremKind, ast::ParseError> {
    match s.trim().to_lowercase().as_str() {
        "theorem" => Ok(ast::TheoremKind::Theorem),
        "lemma" => Ok(ast::TheoremKind::Lemma),
        "corollary" => Ok(ast::TheoremKind::Corollary),
        "proposition" => Ok(ast::TheoremKind::Proposition),
        "claim" => Ok(ast::TheoremKind::Claim),
        other => Err(ast::ParseError::new(format!(
            "unknown theorem kind '{}': expected one of theorem, lemma, corollary, proposition, claim",
            other
        ))),
    }
}

/// Lowers a `#list(ordered: true)[item one][item two][item three]` FuncCall
/// into `Block::List`.
///
/// This exists alongside the native `- `/`+ ` list syntax (still handled by
/// `lower_list` below) as an alternative, explicit way to write a list —
/// useful when a list item needs to itself contain a `#table`/`#theorem`/
/// multi-block body that's awkward to express with the line-based `- `
/// syntax, or when the list is being generated/templated rather than
/// hand-written.
///
/// Each `[...]` body group the parser collected in `fc.bodies` becomes one
/// item verbatim — no reshaping into fixed-width rows the way `#table`
/// does, since a list has no "columns" concept. `ordered` defaults to
/// `false` (unordered), matching `- ` being the more common native form.
fn lower_list_func(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    let ordered = helpers::find_bool_arg(&fc.args, "ordered").unwrap_or(false);

    let items: Vec<Vec<ast::Block>> = match fc.bodies {
        Some(b) => lower_bodies(b)?,
        None => return Err(ast::ParseError::new("#list must take in content blocks")),
    };

    if items.is_empty() {
        return Err(ast::ParseError::new("#list has no items"));
    }

    Ok(ast::Block::List(ast::List { ordered, items }))
}

/// Lowers a `#theorem(kind: "lemma", title: "...")[...]` FuncCall into
/// `Block::Theorem`. Unlike the earlier draft, `kind` is no longer decided
/// by which name the writer typed after `#` — it's a single `#theorem`
/// func, and the *kind* comes from the `kind` argument instead. This means
/// there's exactly one func name to route in `parse_block`'s dispatch table
/// rather than five, at the cost of needing to validate the arg value here.
///
/// Defaults to `TheoremKind::Theorem` when `kind` is omitted, on the theory
/// that "just a theorem" is the common case and shouldn't require
/// boilerplate — same spirit as `parse_heading` treating a bare `#heading`
/// as level 1.
///
/// Body is still required, for the same reason as before: a theorem with no
/// content isn't meaningful, and this is the last point that can reject a
/// missing one before `validate_func_call` stops seeing this node at all.
fn lower_theorem(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    let body = match fc.bodies.as_deref() {
        None | Some([]) => return Err(ast::ParseError::new("#theorem requires a body")),
        Some([single]) => single.clone(),
        Some(bodies) => {
            return Err(ast::ParseError::new(format!(
                "#theorem requires a single body, not {}",
                bodies.len()
            )));
        }
    };

    let kind = match helpers::find_str_arg(&fc.args, "kind") {
        Some(s) => parse_theorem_kind(&s)?,
        None => ast::TheoremKind::Theorem,
    };

    let title = match helpers::find_str_arg(&fc.args, "title") {
        Some(str) => Some(vec![ast::Inline::Text(str)]),
        None => None,
    };

    let label = helpers::find_ident_arg(&fc.args, "label");

    Ok(ast::Block::EnvCommon(ast::EnvCommon {
        body,
        id: None, // Filled in by semantic pass
        label,
        t: ast::EnvType::Theorem(ast::Theorem { kind }),
        title,
    }))
}

fn lower_proof(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    let body = match fc.bodies.as_deref() {
        None | Some([]) => return Err(ast::ParseError::new("#proof requires a body")),
        Some([single]) => single.clone(),
        Some(b) => {
            return Err(ast::ParseError::new(format!(
                "#proof requires a single body, not {}",
                b.len()
            )));
        }
    };
    let of = helpers::find_ident_arg(&fc.args, "of").map(|label| ast::Ref {
        label,
        resolved: None,
    });

    Ok(ast::Block::EnvCommon(ast::EnvCommon {
        body,
        id: None,
        label: helpers::find_ident_arg(&fc.args, "label"), // Note: These should be automatically filled in with the of label
        title: helpers::find_str_arg(&fc.args, "title").map(|s| vec![ast::Inline::Text(s)]),
        t: ast::EnvType::Proof(ast::Proof { of }),
    }))
}

fn lower_generic_env(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    let env_type_name = fc.name.0.as_str();

    let env_type: ast::EnvType = env_type_name
        .try_into()
        .map_err(|e| ast::ParseError::new(e))?;

    let body = match fc.bodies.as_deref() {
        None | Some([]) => {
            return Err(ast::ParseError::new(format!(
                "#{} requires a body",
                env_type_name
            )));
        }
        Some([single]) => single.clone(), // this is a copy of a big chunk of memory, consider rewriting
        Some(bodies) => {
            return Err(ast::ParseError::new(format!(
                "#{} requires a single body, not {}",
                env_type_name,
                bodies.len()
            )));
        }
    };

    let title = match helpers::find_str_arg(&fc.args, "title") {
        Some(str) => Some(vec![ast::Inline::Text(str)]),
        None => None,
    };

    let label = helpers::find_ident_arg(&fc.args, "label");

    Ok(ast::Block::EnvCommon(ast::EnvCommon {
        body,
        id: None, // Filled in by semantic pass
        label,
        t: env_type,
        title,
    }))
}

fn lower_note(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    let body = match fc.bodies.as_deref() {
        None | Some([]) => return Err(ast::ParseError::new("#note requires a body")),
        Some([single]) => single.clone(),
        Some(bodies) => {
            return Err(ast::ParseError::new(format!(
                "#note requires a single body, not {}",
                bodies.len()
            )));
        }
    };

    let title = helpers::find_str_arg(&fc.args, "title");

    Ok(ast::Block::Note(ast::Note { body, title }))
}

fn lower_concept(fc: ast::FuncCall) -> Result<ast::Inline, ast::ParseError> {
    let name = match helpers::find_str_arg(&fc.args, "name") {
        Some(s) => s,
        None => return Err(ast::ParseError::new("#concept requires a name argument")),
    };

    Ok(ast::Inline::Concept(ast::Concept {
        name,
        id: None, // NOTE: Implement this!
    }))
}
/*


fn lower_plot(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    let body = match fc.bodies.as_deref() {
        Some([single]) => single.clone(),
        _ => return Err(ast::ParseError::new("#plot requires exactly one body")),
    };
    let (mut series, mut params) = (vec![], vec![]);
    for block in body {
        match block {
            ast::Block::FuncCall(c) => match c.name.0.as_str() {
                "curve" => series.push(lower_curve(&c)?),
                "points" => series.push(lower_points(&c)?),
                "param" => params.push(lower_param(&c)?),
                other => {
                    return Err(ast::ParseError::new(format!(
                        "unknown #plot child #{other}"
                    )));
                }
            },
            _ => {
                return Err(ast::ParseError::new(
                    "#plot body may only contain #curve, #points, #param",
                ));
            }
        }
    }
    // ...build Axis from find_f64_arg(&fc.args, "xmin") etc. (accept Int *or* Float)
    Ok(ast::Block::Plot(ast::Plot {
        /* ... */ id: None,
        label: find_ident_arg(&fc.args, "label"),
    }))
}
 */
// ── Inline lowering ─────────────────────────────────────────────────────
// Mirrors lower_block/lower_blocks, but for the horizontal Inline tree.
// Needed because inline func calls (today just #concept) can appear
// anywhere ordinary text can — nested inside *bold*, _italic_, or another
// inline func call's body — not just at the top level of a paragraph.

fn lower_inlines(inlines: Vec<ast::Inline>) -> Result<Vec<ast::Inline>, ast::ParseError> {
    inlines.into_iter().map(lower_inline).collect()
}

fn lower_inline(inline: ast::Inline) -> Result<ast::Inline, ast::ParseError> {
    match inline {
        ast::Inline::FuncCall(mut fc) => {
            fc.bodies = match fc.bodies.take() {
                Some(b) => Some(lower_bodies(b)?),
                None => None,
            };

            match fc.name.0.as_str() {
                "concept" => lower_concept(fc),
                _ => Ok(ast::Inline::FuncCall(fc)),
            }
        }

        ast::Inline::Bold(inner) => Ok(ast::Inline::Bold(lower_inlines(inner)?)),
        ast::Inline::Italic(inner) => Ok(ast::Inline::Italic(lower_inlines(inner)?)),

        other => Ok(other),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;

    /// Parses source and runs it through the lowering pass, so tests read
    /// the same way json.rs's `resolved_from` does — from source text, not
    /// hand-built ASTs.
    fn lowered_from(source: &str) -> ast::Document {
        let doc = parser::parse(source).expect("source should parse");
        lower_document(doc).expect("should lower")
    }

    #[test]
    fn table_lowers_into_rows() {
        let doc = lowered_from("#table(columns: 2)[a][b][c][d]");
        assert_eq!(doc.body.len(), 1);
        match &doc.body[0] {
            ast::Block::Table(t) => {
                assert_eq!(t.columns, 2);
                assert_eq!(t.header_rows, 0);
                assert_eq!(t.rows.len(), 2);
                assert_eq!(t.rows[0].len(), 2);
            }
            other => panic!("expected Table, got {:?}", other),
        }
    }

    #[test]
    fn header_rows_argument_is_read() {
        let doc = lowered_from("#table(columns: 2, header-rows: 1)[h1][h2][a][b]");
        match &doc.body[0] {
            ast::Block::Table(t) => assert_eq!(t.header_rows, 1),
            other => panic!("expected Table, got {:?}", other),
        }
    }

    #[test]
    fn missing_columns_arg_is_an_error() {
        let doc = parser::parse("#table[a][b][c][d]").unwrap();
        let err = lower_document(doc).unwrap_err();
        assert!(err.message.contains("columns"));
    }

    #[test]
    fn uneven_cell_count_is_an_error() {
        let doc = parser::parse("#table(columns: 2)[a][b][c]").unwrap();
        let err = lower_document(doc).unwrap_err();
        assert!(err.message.contains("does not divide evenly"));
    }

    #[test]
    fn header_rows_exceeding_row_count_is_an_error() {
        let doc = parser::parse("#table(columns: 2, header-rows: 5)[a][b][c][d]").unwrap();
        let err = lower_document(doc).unwrap_err();
        assert!(err.message.contains("header-rows"));
    }

    #[test]
    fn non_table_func_calls_pass_through_unchanged() {
        let doc = lowered_from(r#"#test_func(type: warning)[heads up]"#);
        match &doc.body[0] {
            ast::Block::FuncCall(fc) => assert_eq!(fc.name.0, "test_func"),
            other => panic!("expected FuncCall, got {:?}", other),
        }
    }

    #[test]
    fn figure_img_lowers_into_image() {
        let doc = lowered_from(r#"#figure_img(src: "test.jpg")"#);
        assert_eq!(doc.body.len(), 1);
        match &doc.body[0] {
            ast::Block::Image(img) => {
                assert_eq!(img.src, "test.jpg");
                assert_eq!(img.caption, None);
            }
            other => panic!("expected Image, got {:?}", other),
        }
    }

    #[test]
    fn figure_img_with_caption_lowers() {
        let doc = lowered_from(r#"#figure_img(src: "test.jpg", caption: "a cat")"#);
        match &doc.body[0] {
            ast::Block::Image(img) => assert_eq!(img.caption.as_deref(), Some("a cat")),
            other => panic!("expected Image, got {:?}", other),
        }
    }

    #[test]
    fn figure_img_missing_src_is_an_error() {
        let doc = parser::parse(r#"#figure_img(caption: "a cat")"#).unwrap();
        let err = lower_document(doc).unwrap_err();
        assert!(err.message.contains("src"));
    }

    #[test]
    fn figure_img_with_body_is_an_error() {
        let doc = parser::parse(r#"#figure_img(src: "test.jpg")[oops]"#).unwrap();
        let err = lower_document(doc).unwrap_err();
        assert!(err.message.contains("does not take a body"));
    }

    /* NOTE:  This test is commented out since the design decision
              of whether to allow inline tables is not taken yet
    #[test]
    fn nested_table_inside_list_item_is_lowered() {
        // A #table nested inside a list item's blocks should still be
        // lowered, not just top-level tables.
        let tokens = lexer::tokenize("- #table(columns: 2)[a][b][c][d]").unwrap();
        lexer::print_tokens(&tokens);
        let doc = lowered_from("- #table(columns: 2)[a][b][c][d]");

        println!("DOC {}", doc.to_string());
        match &doc.body[0] {
            ast::Block::List(l) => match &l.items[0][0] {
                ast::Block::Table(t) => assert_eq!(t.columns, 2),
                other => panic!("expected Table inside list item, got {:?}", other),
            },
            other => panic!("expected List, got {:?}", other),
        }
    }
    */

    #[cfg(test)]
    mod theorem_definition_tests {
        use super::*;

        #[test]
        fn theorem_defaults_to_kind_theorem() {
            let doc = parser::parse("#theorem[Every prime > 2 is odd.]").unwrap();
            let doc = lower_document(doc).expect("Document should lower");

            match &doc.body[0] {
                ast::Block::EnvCommon(e) => match &e.t {
                    ast::EnvType::Theorem(t) => {
                        assert_eq!(t.kind, ast::TheoremKind::Theorem);
                        assert!(e.title.is_none());
                    }
                    _ => panic!("expected theorem"),
                },

                _ => panic!("expected theorem"),
            }
        }

        #[test]
        fn theorem_kind_from_arg() {
            let doc = parser::parse(r#"#theorem(kind: "lemma")[A helper fact.]"#).unwrap();
            let doc = lower_document(doc).expect("Document should lower");
            match &doc.body[0] {
                ast::Block::EnvCommon(e) => match &e.t {
                    ast::EnvType::Theorem(t) => assert_eq!(t.kind, ast::TheoremKind::Lemma),
                    _ => panic!("expected theorem"),
                },
                _ => panic!("expected env of type theorem"),
            }
        }

        #[test]
        fn theorem_unknown_kind_errors() {
            let doc = parser::parse(r#"#theorem(kind: "banana")[huh]"#).unwrap();
            let result = lower_document(doc);

            assert!(result.unwrap_err().message.contains("unknown theorem kind"));
        }

        #[test]
        fn theorem_title_and_label_captured() {
            let doc = parser::parse(
                r#"#theorem(kind: "corollary", title: "Pythagoras", label: pyth)[a^2+b^2=c^2]"#,
            )
            .unwrap();
            let doc = lower_document(doc).expect("Document should lower");

            match &doc.body[0] {
                ast::Block::EnvCommon(e) => match &e.t {
                    ast::EnvType::Theorem(t) => {
                        assert_eq!(t.kind, ast::TheoremKind::Corollary);
                        assert_eq!(
                            e.title,
                            Some(vec![ast::Inline::Text(String::from("Pythagoras"))])
                        );
                        assert_eq!(e.label, Some(ast::NodeId::new("pyth")));
                    }
                    _ => panic!("expected theorem"),
                },
                _ => panic!("expected theorem"),
            }
        }

        #[test]
        fn theorem_without_body_errors() {
            let doc = parser::parse(r#"#theorem(kind: "lemma")"#).expect("Document should parse");
            let result = lower_document(doc);

            assert!(result.is_err());
            assert!(result.unwrap_err().message.contains("requires a body"));
        }

        #[test]
        fn definition_term_and_label_captured() {
            let doc = parser::parse(
                r#"#definition(title: "Group", label: grp-def)[A set with an operation...]"#,
            )
            .unwrap();
            let doc = lower_document(doc).expect("Document should lower");

            match &doc.body[0] {
                ast::Block::EnvCommon(e) => match &e.t {
                    ast::EnvType::Definition => {
                        assert_eq!(
                            e.title,
                            Some(vec![ast::Inline::Text(String::from("Group"))])
                        );
                        assert_eq!(e.label, Some(ast::NodeId::new("grp-def")));
                    }
                    _ => panic!("expected definition"),
                },
                _ => panic!("expected definition"),
            }
        }

        #[test]
        fn definition_term_is_optional() {
            let doc = parser::parse("#definition[Some unnamed concept.]").unwrap();
            let doc = lower_document(doc).expect("Document should lower");

            match &doc.body[0] {
                ast::Block::EnvCommon(e) => match &e.t {
                    ast::EnvType::Definition => assert!(e.title.is_none()),
                    _ => panic!("expected definition"),
                },
                _ => panic!("expected definition"),
            }
        }

        #[test]
        fn definition_without_body_errors() {
            let doc =
                parser::parse(r#"#definition(term: "Group")"#).expect("Document should parse");
            let result = lower_document(doc);

            assert!(result.is_err());
            assert!(result.unwrap_err().message.contains("requires a body"));
        }

        #[test]
        fn test_find_bool_arg_1() {
            let arguments = vec![ast::Arg::Named {
                key: "ordered".to_string(),
                value: ast::Value::Bool(true),
            }];
            match helpers::find_bool_arg(&arguments, "ordered") {
                Some(b) => assert!(b),
                None => {
                    panic!("Expected to find ordered argument. The argument is present in the test")
                }
            }
        }

        #[cfg(test)]
        mod list_func_tests {
            use super::*;

            #[test]
            fn list_func_lowers_items_from_bracket_groups() {
                let doc = parser::parse("#list[first][second][third]").unwrap();
                let doc = lower_document(doc).expect("Document should lower");

                assert_eq!(doc.body.len(), 1);
                match &doc.body[0] {
                    ast::Block::List(l) => {
                        assert_eq!(l.items.len(), 3);
                        assert!(!l.ordered, "should default to unordered");
                    }
                    other => panic!("expected List, got {:?}", other),
                }
            }

            #[test]
            fn list_func_defaults_to_unordered() {
                let doc = parser::parse("#list[a][b]").unwrap();
                let doc = lower_document(doc).expect("Document should lower");

                match &doc.body[0] {
                    ast::Block::List(l) => assert!(!l.ordered),
                    other => panic!("expected List, got {:?}", other),
                }
            }

            #[test]
            fn list_func_ordered_true_is_read() {
                let doc = parser::parse("#list(ordered: true)[a][b]").unwrap();
                let doc = lower_document(doc).expect("Document should lower");

                match &doc.body[0] {
                    ast::Block::List(l) => assert!(l.ordered),
                    other => panic!("expected List, got {:?}", other),
                }
            }

            #[test]
            fn list_func_ordered_false_is_explicit() {
                let doc = parser::parse("#list(ordered: false)[a][b]").unwrap();
                let doc = lower_document(doc).expect("Document should lower");

                match &doc.body[0] {
                    ast::Block::List(l) => assert!(!l.ordered),
                    other => panic!("expected List, got {:?}", other),
                }
            }

            #[test]
            fn list_func_item_content_is_preserved() {
                let doc = parser::parse("#list[first item][second item]").unwrap();
                let doc = lower_document(doc).expect("Document should lower");

                match &doc.body[0] {
                    ast::Block::List(l) => match &l.items[0][0] {
                        ast::Block::Paragraph(inlines) => {
                            assert!(
                                matches!(&inlines[0], ast::Inline::Text(t) if t == "first item")
                            );
                        }
                        other => panic!("expected paragraph in item, got {:?}", other),
                    },
                    other => panic!("expected List, got {:?}", other),
                }
            }

            #[test]
            fn list_func_item_can_contain_nested_construct() {
                // A #table nested inside a #list item should still be lowered,
                // proving lower_list_func routes each item through lower_bodies
                // rather than taking the raw blocks verbatim.
                let doc = parser::parse("#list[#table(columns: 2)[a][b][c][d]]").unwrap();
                let doc = lower_document(doc).expect("Document should lower");

                match &doc.body[0] {
                    ast::Block::List(l) => match &l.items[0][0] {
                        ast::Block::Table(t) => {
                            assert_eq!(t.columns, 2);
                            assert_eq!(t.rows.len(), 2);
                        }
                        other => panic!("expected Table nested in list item, got {:?}", other),
                    },
                    other => panic!("expected List, got {:?}", other),
                }
            }

            #[test]
            fn list_func_no_bodies_is_an_error() {
                let doc = parser::parse("#list").unwrap();
                let err = lower_document(doc).unwrap_err();
                assert!(err.message.contains("must take in content blocks"));
            }

            #[test]
            fn native_list_syntax_still_works_unchanged() {
                // Sanity check that adding #list didn't disturb the native `- `
                // dispatch in lower_block, which still routes through lower_list.
                let doc = parser::parse("- a\n- b").unwrap();
                let doc = lower_document(doc).expect("Document should lower");

                match &doc.body[0] {
                    ast::Block::List(l) => assert_eq!(l.items.len(), 2),
                    other => panic!("expected List, got {:?}", other),
                }
            }
        }
    }

    #[cfg(test)]
    mod example_tests {
        use super::*;

        fn ensure_env(block: &ast::Block) -> &ast::EnvCommon {
            match block {
                ast::Block::EnvCommon(e) => e,
                _ => panic!("Expected env_common"),
            }
        }

        #[test]
        fn example_lowers_into_env() {
            let doc = lowered_from("#example[Take n = 3.]");
            assert_eq!(doc.body.len(), 1);
            let env = ensure_env(&doc.body[0]);
            assert_eq!(env.t.type_name(), "example");
        }

        #[test]
        fn example_title_is_optional() {
            let doc = lowered_from("#example[Untitled example.]");
            let env = ensure_env(&doc.body[0]);
            assert!(env.title.is_none());
        }

        #[test]
        fn example_title_and_label_captured() {
            let doc =
                lowered_from("#example(label: fib-ex)[\nFirst paragraph\n\nSecond paragraph\n]");

            println!("Doc: {:?}", doc);

            let env = ensure_env(&doc.body[0]);
            assert_eq!(env.label, Some(ast::NodeId::new("fib-ex")));
            assert!(
                env.id.is_none(),
                "ids are assigned by semantic::resolve, not lowering"
            );
        }

        #[test]
        fn example_body_is_preserved() {
            let doc = lowered_from("#example[\nFirst paragraph\n\nSecond paragraph\n]");
            let env = ensure_env(&doc.body[0]);
            assert_eq!(env.body.len(), 2);
        }

        #[test]
        fn example_without_body_errors() {
            let doc = parser::parse(r#"#example(title: "Empty")"#).expect("Document should parse");
            let err = lower_document(doc).unwrap_err();
            assert!(err.message.contains("requires a body"));
        }

        #[test]
        fn example_with_multiple_bodies_errors() {
            let doc = parser::parse("#example[a][b]").expect("Document should parse");
            let err = lower_document(doc).unwrap_err();
            assert!(err.message.contains("single body"));
        }

        #[test]
        fn example_nested_inside_other_func_call_is_lowered() {
            let doc = lowered_from("#note[\n#example[inner]\n]");
            match &doc.body[0] {
                ast::Block::Note(note) => {
                    let body = &note.body;
                    ensure_env(&body[0]);
                }
                other => panic!("expected Note, got {:?}", other),
            }
        }

        #[test]
        fn example_nested_inside_another_environment_is_lowered() {
            // An env body is Vec<Block>, so lowering must recurse into it as well.
            // This fails if lower_block only recurses into FuncCall and List.
            let doc = lowered_from("#definition[\n#example[inner]\n]");
            match &doc.body[0] {
                ast::Block::EnvCommon(outer) => {
                    ensure_env(&outer.body[0]);
                }
                other => panic!("expected Block::Env, got {:?}", other),
            }
        }

        #[test]
        fn example_stray_argument_is_not_rejected_by_lowering() {
            // Lowering only lifts out `title` and `label`. Flip this if you add strictness.
            let doc = parser::parse(r#"#example(difficulty: hard)[x]"#).unwrap();
            assert!(lower_document(doc).is_ok());
        }
    }

    #[cfg(test)]
    mod plot_tests {
        use super::*;

        fn err_of(src: &str) -> String {
            lower_document(parser::parse(src).unwrap())
                .unwrap_err()
                .message
        }

        fn plot_of(doc: &ast::Document) -> &ast::Plot {
            match &doc.body[0] {
                ast::Block::Plot(p) => p,
                other => panic!("expected Plot, got {:?}", other),
            }
        }

        #[test]
        fn curve_lowers_into_function_series() {
            let doc = lowered_from(
                "#plot(xmin: 0, xmax: 6, ymin: 0, ymax: 40, caption: \"Sq\", label: sq-plot, height: 300)[\n#curve(expr: \"x^2\", color: blue, dashed: true)\n]",
            );
            let p = plot_of(&doc);
            assert_eq!((p.x.min, p.x.max), (Some(0.0), Some(6.0)));
            assert_eq!(p.caption.as_deref(), Some("Sq"));
            assert_eq!(p.label, Some(ast::NodeId::new("sq-plot")));
            assert_eq!(p.height, Some(300));
            assert!(p.id.is_none());
            match &p.series[0] {
                ast::Series::Function { domain, style, .. } => {
                    assert!(domain.is_none());
                    assert_eq!(style.color, Some(ast::Color("#1f77b4".into())));
                    assert_eq!(style.dash, ast::Dash::Dashed);
                }
                other => panic!("expected Function, got {:?}", other),
            }
        }

        #[test]
        fn param_is_in_scope_for_curves() {
            let doc = lowered_from(
                "#plot(xmin: 0, xmax: 6)[\n#param(name: \"a\", min: 0, max: 3, default: 1)\n#curve(expr: \"a*sin(x)\")\n]",
            );
            let p = plot_of(&doc);
            assert_eq!(p.params.len(), 1);
            assert_eq!(p.params[0].default, 1.0);
        }

        #[test]
        fn curve_with_unknown_variable_errors() {
            let m = err_of("#plot(xmin: 0, xmax: 6)[\n#curve(expr: \"a*x\")\n]");
            assert!(m.contains("unknown variable 'a'"), "{m}");
        }

        #[test]
        fn curve_with_own_domain_needs_no_x_range() {
            let doc = lowered_from("#plot[\n#curve(expr: \"x\", from: 0, to: 1)\n]");
            assert_eq!(plot_of(&doc).series.len(), 1);
        }

        #[test]
        fn curve_without_any_x_range_errors() {
            let m = err_of("#plot[\n#curve(expr: \"x\")\n]");
            assert!(m.contains("xmin"), "{m}");
        }

        #[test]
        fn bad_expression_errors() {
            let m = err_of("#plot(xmin: 0, xmax: 1)[\n#curve(expr: \"2x\")\n]");
            assert!(m.contains("invalid expr"), "{m}");
        }

        #[test]
        fn unknown_plot_argument_errors() {
            let m = err_of("#plot(xmin: 0, xmax: 1, colour: red)[\n#curve(expr: \"x\")\n]");
            assert!(m.contains("unknown argument 'colour'"), "{m}");
        }

        #[test]
        fn wrong_argument_type_errors() {
            let m = err_of("#plot(xmin: \"a\", xmax: 1)[\n#curve(expr: \"x\")\n]");
            assert!(m.contains("'xmin' must be a finite number"), "{m}");
        }

        #[test]
        fn unknown_child_errors() {
            let m = err_of("#plot(xmin: 0, xmax: 1)[\n#banana(x: 1)\n]");
            assert!(m.contains("unknown #plot child #banana"), "{m}");
        }

        #[test]
        fn missing_body_errors() {
            assert!(err_of("#plot(xmin: 0, xmax: 1)").contains("exactly one body"));
        }

        #[test]
        fn inverted_range_errors() {
            let m = err_of("#plot(xmin: 5, xmax: 1)[\n#curve(expr: \"x\")\n]");
            assert!(m.contains("must be less than"), "{m}");
        }

        #[test]
        fn empty_plot_errors() {
            let m = err_of("#plot(xmin: 0, xmax: 1)[\n#param(name: \"a\", min: 0, max: 1)\n]");
            assert!(m.contains("at least one"), "{m}");
        }

        #[test]
        fn duplicate_param_errors() {
            let m = err_of(
                "#plot(xmin: 0, xmax: 1)[\n#param(name: \"a\", min: 0, max: 1)\n#param(name: \"a\", min: 0, max: 2)\n#curve(expr: \"x\")\n]",
            );
            assert!(m.contains("duplicate"), "{m}");
        }

        #[test]
        fn reserved_and_out_of_range_params_error() {
            assert!(err_of("#plot(xmin: 0, xmax: 1)[\n#param(name: \"x\", min: 0, max: 1)\n#curve(expr: \"x\")\n]").contains("reserved"));
            assert!(err_of("#plot(xmin: 0, xmax: 1)[\n#param(name: \"a\", min: 0, max: 1, default: 5)\n#curve(expr: \"x\")\n]").contains("default"));
        }

        #[test]
        fn dashed_and_dotted_conflict() {
            let m = err_of(
                "#plot(xmin: 0, xmax: 1)[\n#curve(expr: \"x\", dashed: true, dotted: true)\n]",
            );
            assert!(m.contains("mutually exclusive"), "{m}");
        }

        #[test]
        fn points_lower_with_default_marker() {
            let doc = lowered_from("#plot[\n#points(points: \"0,0; 1,2.5; 2,4;\")\n]");
            match &plot_of(&doc).series[0] {
                ast::Series::Points { points, style } => {
                    assert_eq!(points, &vec![(0.0, 0.0), (1.0, 2.5), (2.0, 4.0)]);
                    assert_eq!(style.marker, Some(ast::Marker::Circle));
                }
                other => panic!("expected Points, got {:?}", other),
            }
        }

        #[test]
        fn malformed_points_error() {
            assert!(err_of("#plot[\n#points(points: \"0,0; 1\")\n]").contains("x,y"));
            assert!(err_of("#plot[\n#points(points: \"\")\n]").contains("empty"));
        }

        #[test]
        fn color_parsing() {
            assert_eq!(plot::parse_color("t", "#F00").unwrap().0, "#ff0000");
            assert_eq!(plot::parse_color("t", "#AbCdEf").unwrap().0, "#abcdef");
            assert_eq!(plot::parse_color("t", "Grey").unwrap().0, "#7f7f7f");
            assert!(plot::parse_color("t", "#12").is_err());
            assert!(plot::parse_color("t", "chartreuse").is_err());
        }

        #[test]
        fn plot_nested_in_list_item_is_lowered() {
            let doc = lowered_from("#list[#plot(xmin: 0, xmax: 1)[\n#curve(expr: \"x\")\n]]");
            match &doc.body[0] {
                ast::Block::List(l) => assert!(matches!(l.items[0][0], ast::Block::Plot(_))),
                other => panic!("expected List, got {:?}", other),
            }
        }

        #[test]
        fn two_d_plot_has_dim_2_and_no_z() {
            let doc = lowered_from("#plot(xmin: 0, xmax: 1)[\n#curve(expr: \"x\")\n]");
            let p = plot_of(&doc);
            assert_eq!(p.dim, 2);
            assert!(p.z.is_none());
        }

        #[test]
        fn surface_lowers_using_plot_ranges() {
            let doc = lowered_from(
                "#plot(xmin: 0, xmax: 2, ymin: 0, ymax: 3, zmin: 0, zmax: 1)[\n#surface(expr: \"sin(x)*cos(y)\", color: blue)\n]",
            );
            let p = plot_of(&doc);
            assert_eq!(p.dim, 3);
            assert!(p.z.is_some());
            match &p.series[0] {
                ast::Series::Surface { x, y, style, .. } => {
                    assert_eq!(*x, (0.0, 2.0));
                    assert_eq!(*y, (0.0, 3.0));
                    assert_eq!(style.color, Some(ast::Color("#1f77b4".into())));
                }
                other => panic!("expected Surface, got {:?}", other),
            }
        }

        #[test]
        fn surface_own_domain_overrides_plot_range() {
            let doc = lowered_from(
                "#plot(xmin: 0, xmax: 9)[\n#surface(expr: \"x*y\", xmin: 1, xmax: 2, ymin: 0, ymax: 1)\n]",
            );
            match &plot_of(&doc).series[0] {
                ast::Series::Surface { x, .. } => assert_eq!(*x, (1.0, 2.0)),
                other => panic!("expected Surface, got {:?}", other),
            }
        }

        #[test]
        fn surface_without_any_domain_errors() {
            let m = err_of("#plot[\n#surface(expr: \"x*y\")\n]");
            assert!(m.contains("needs both 'xmin' and 'xmax'"), "{m}");
        }

        #[test]
        fn surface_inverted_domain_errors() {
            let m =
                err_of("#plot[\n#surface(expr: \"x*y\", xmin: 5, xmax: 1, ymin: 0, ymax: 1)\n]");
            assert!(m.contains("must be less than"), "{m}");
        }

        #[test]
        fn surface_may_use_params_but_not_t() {
            let doc = lowered_from(
                "#plot(xmin: 0, xmax: 1, ymin: 0, ymax: 1)[\n#param(name: \"a\", min: 0, max: 3)\n#surface(expr: \"a*x*y\")\n]",
            );
            assert_eq!(plot_of(&doc).params.len(), 1);
            let m =
                err_of("#plot(xmin: 0, xmax: 1, ymin: 0, ymax: 1)[\n#surface(expr: \"x*t\")\n]");
            assert!(m.contains("unknown variable 't'"), "{m}");
        }

        #[test]
        fn param_surface_lowers() {
            let doc = lowered_from(
                "#plot[\n#param_surface(x: \"cos(u)*sin(v)\", y: \"sin(u)*sin(v)\", z: \"cos(v)\", umin: 0, umax: 6, vmin: 0, vmax: 3)\n]",
            );
            let p = plot_of(&doc);
            assert_eq!(p.dim, 3);
            match &p.series[0] {
                ast::Series::ParamSurface { u, v, .. } => {
                    assert_eq!(*u, (0.0, 6.0));
                    assert_eq!(*v, (0.0, 3.0));
                }
                other => panic!("expected ParamSurface, got {:?}", other),
            }
        }

        #[test]
        fn param_surface_requires_its_ranges() {
            let m = err_of("#plot[\n#param_surface(x: \"u\", y: \"v\", z: \"u*v\")\n]");
            assert!(m.contains("needs both 'umin' and 'umax'"), "{m}");
        }

        #[test]
        fn param_surface_rejects_x_as_variable() {
            let m = err_of(
                "#plot[\n#param_surface(x: \"x\", y: \"v\", z: \"u\", umin: 0, umax: 1, vmin: 0, vmax: 1)\n]",
            );
            assert!(m.contains("unknown variable 'x'"), "{m}");
        }

        #[test]
        fn curve3d_lowers_with_line_style() {
            let doc = lowered_from(
                "#plot[\n#curve3d(x: \"cos(t)\", y: \"sin(t)\", z: \"t\", tmin: 0, tmax: 12, dashed: true)\n]",
            );
            let p = plot_of(&doc);
            assert_eq!(p.dim, 3);
            match &p.series[0] {
                ast::Series::Curve3D { t, style, .. } => {
                    assert_eq!(*t, (0.0, 12.0));
                    assert_eq!(style.dash, ast::Dash::Dashed);
                }
                other => panic!("expected Curve3D, got {:?}", other),
            }
        }

        #[test]
        fn mixing_2d_and_3d_errors() {
            let m = err_of(
                "#plot(xmin: 0, xmax: 1)[\n#curve(expr: \"x\")\n#curve3d(x: \"t\", y: \"t\", z: \"t\", tmin: 0, tmax: 1)\n]",
            );
            assert!(m.contains("cannot mix"), "{m}");
        }

        #[test]
        fn z_axis_args_rejected_on_2d_plot() {
            let m = err_of("#plot(xmin: 0, xmax: 1, zmin: 0)[\n#curve(expr: \"x\")\n]");
            assert!(m.contains("only apply to 3D"), "{m}");
        }

        #[test]
        fn surface_rejects_line_style_keys() {
            let m = err_of(
                "#plot[\n#surface(expr: \"x*y\", xmin: 0, xmax: 1, ymin: 0, ymax: 1, dashed: true)\n]",
            );
            assert!(m.contains("unknown argument 'dashed'"), "{m}");
        }

        #[test]
        fn y_and_z_are_reserved_param_names() {
            let m = err_of(
                "#plot(xmin: 0, xmax: 1)[\n#param(name: \"y\", min: 0, max: 1)\n#curve(expr: \"x\")\n]",
            );
            assert!(m.contains("reserved"), "{m}");
        }

        #[test]
        fn vector_lowers_without_axis_range() {
            let doc = lowered_from("#plot[\n#vector(dx: 1, dy: 2, color: red)\n]");
            let p = plot_of(&doc);
            assert_eq!(p.dim, 2);
            match &p.series[0] {
                ast::Series::Vector {
                    x, dx, dy, style, ..
                } => {
                    assert_eq!(*x, crate::expr::Expr::Num(0.0)); // default origin
                    assert_eq!(*dx, crate::expr::Expr::Num(1.0));
                    assert_eq!(*dy, crate::expr::Expr::Num(2.0));
                    assert_eq!(style.color, Some(ast::Color("#d62728".into())));
                }
                other => panic!("expected Vector, got {:?}", other),
            }
        }

        #[test]
        fn vector_components_may_use_params() {
            let doc = lowered_from(
                "#plot[\n#param(name: \"a\", min: 0, max: 2)\n#vector(dx: \"a*2\", dy: 1)\n]",
            );
            assert_eq!(plot_of(&doc).series.len(), 1);
        }

        #[test]
        fn vector_missing_component_errors() {
            let m = err_of("#plot[\n#vector(dx: 1)\n]");
            assert!(m.contains("requires a 'dy'"), "{m}");
        }

        #[test]
        fn vector_rejects_x_variable_and_dash() {
            let m = err_of("#plot[\n#vector(dx: \"x\", dy: 1)\n]");
            assert!(m.contains("unknown variable 'x'"), "{m}");
            let m = err_of("#plot[\n#vector(dx: 1, dy: 1, dashed: true)\n]");
            assert!(m.contains("unknown argument 'dashed'"), "{m}");
        }

        #[test]
        fn vector3d_sets_dim_3() {
            let doc = lowered_from("#plot[\n#vector3d(dx: 1, dy: 1, dz: 1, dashed: true)\n]");
            let p = plot_of(&doc);
            assert_eq!(p.dim, 3);
            assert!(p.z.is_some());
        }

        #[test]
        fn mixing_vector_and_surface_errors() {
            let m = err_of(
                "#plot(xmin: 0, xmax: 1, ymin: 0, ymax: 1)[\n#vector(dx: 1, dy: 1)\n#surface(expr: \"x*y\")\n]",
            );
            assert!(m.contains("cannot mix"), "{m}");
        }

        #[test]
        fn vector_field_uses_plot_ranges() {
            let doc = lowered_from(
                "#plot(xmin: -2, xmax: 2, ymin: -2, ymax: 2)[\n#vector_field(dx: \"-y\", dy: \"x\", nx: 5, ny: 4)\n]",
            );
            match &plot_of(&doc).series[0] {
                ast::Series::VectorField {
                    x,
                    y,
                    nx,
                    ny,
                    scale,
                    ..
                } => {
                    assert_eq!(*x, (-2.0, 2.0));
                    assert_eq!(*y, (-2.0, 2.0));
                    assert_eq!((*nx, *ny), (5, 4));
                    assert!(scale.is_none());
                }
                other => panic!("expected VectorField, got {:?}", other),
            }
        }

        #[test]
        fn vector_field_errors() {
            let m = err_of("#plot[\n#vector_field(dx: \"x\", dy: \"y\")\n]");
            assert!(m.contains("needs both 'xmin' and 'xmax'"), "{m}");
            let m = err_of(
                "#plot(xmin: 0, xmax: 1, ymin: 0, ymax: 1)[\n#vector_field(dx: 1, dy: 1, nx: 1)\n]",
            );
            assert!(m.contains("'nx' must be between 2 and 25"), "{m}");
            let m = err_of(
                "#plot(xmin: 0, xmax: 1, ymin: 0, ymax: 1)[\n#vector_field(dx: \"z\", dy: 1)\n]",
            );
            assert!(m.contains("unknown variable 'z'"), "{m}");
        }

        #[test]
        fn vector_field3d_lowers_and_needs_z_range() {
            let doc = lowered_from(
                "#plot(xmin: 0, xmax: 1, ymin: 0, ymax: 1, zmin: 0, zmax: 1)[\n#vector_field3d(dx: \"y\", dy: \"z\", dz: \"x\", nx: 3, ny: 3, nz: 3)\n]",
            );
            let p = plot_of(&doc);
            assert_eq!(p.dim, 3);
            match &p.series[0] {
                ast::Series::VectorField3D { z, nz, .. } => {
                    assert_eq!(*z, (0.0, 1.0));
                    assert_eq!(*nz, 3);
                }
                other => panic!("expected VectorField3D, got {:?}", other),
            }
            let m = err_of(
                "#plot(xmin: 0, xmax: 1, ymin: 0, ymax: 1)[\n#vector_field3d(dx: 1, dy: 1, dz: 1)\n]",
            );
            assert!(m.contains("needs both 'zmin' and 'zmax'"), "{m}");
        }
    }
}
