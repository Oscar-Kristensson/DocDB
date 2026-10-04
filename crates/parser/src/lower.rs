use crate::ast::{self, NodeId};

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
        "table"      => lower_table(fc),
        "figure_img" => lower_figure_img(fc),
        "theorem"    => lower_theorem(fc),
        "definition" => lower_definition(fc),
        "note"       => lower_note(fc),
        "list"       => lower_list_func(fc),
        "deep_dive"  => lower_deep_dive(fc),
        "example"  => lower_example(fc),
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
    let columns = find_int_arg(&fc.args, "columns").ok_or_else(|| {
        ast::ParseError::new("#table requires a numeric 'columns' argument")
    })?;

    if columns <= 0 {
        return Err(ast::ParseError::new("#table 'columns' must be greater than 0"));
    }

    let header_rows = find_int_arg(&fc.args, "header-rows").unwrap_or(0);
    let label = find_ident_arg(&fc.args, "label");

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

    let rows: Vec<Vec<Vec<ast::Block>>> = cells
        .chunks(columns)
        .map(|row| row.to_vec())
        .collect();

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

    let src = find_str_arg(&fc.args, "src")
        .ok_or_else(|| ast::ParseError::new("#figure_img requires a 'src' argument"))?;
    let caption = find_str_arg(&fc.args, "caption");
    let label = find_ident_arg(&fc.args, "label");
    let height = find_int_arg(&fc.args, "height");

    Ok(ast::Block::Image(ast::Image {
        src,
        caption,
        id: None,
        label,
        height
    }))
}



/// Parses a `kind` argument value into a `TheoremKind`. Case-insensitive
/// since args come through as free-form `Value::Str` (see `parse_args`),
/// so there's no lexer-level guarantee about casing the way there is for
/// `"h1".."h6"` in `parse_heading`.
fn parse_theorem_kind(s: &str) -> Result<ast::TheoremKind, ast::ParseError> {
    match s.trim().to_lowercase().as_str() {
        "theorem"     => Ok(ast::TheoremKind::Theorem),
        "lemma"       => Ok(ast::TheoremKind::Lemma),
        "corollary"   => Ok(ast::TheoremKind::Corollary),
        "proposition" => Ok(ast::TheoremKind::Proposition),
        "claim"       => Ok(ast::TheoremKind::Claim),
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
    let ordered = find_bool_arg(&fc.args, "ordered").unwrap_or(false);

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
        Some(bodies) => return Err(ast::ParseError::new(format!(
            "#theorem requires a single body, not {}",
            bodies.len()
        ))),
    };

    let kind = match find_str_arg(&fc.args, "kind") {
        Some(s) => parse_theorem_kind(&s)?,
        None => ast::TheoremKind::Theorem,
    };

    let title = match find_str_arg(&fc.args, "title") {
        Some(str) => Some(vec![ast::Inline::Text(str)]),
        None => None,
    };

    let label = find_ident_arg(&fc.args, "label");
    

    Ok(ast::Block::EnvCommon(ast::EnvCommon {
        body, 
        id: None, // Filled in by semantic pass
        label, 
        t: ast::EnvType::Theorem(ast::Theorem { kind, title})
    }))

}



fn lower_deep_dive(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    let body = match fc.bodies.as_deref() {
        None | Some([]) => return Err(ast::ParseError::new("#deep_dive requires a body")),
        Some([single]) => single.clone(),
        Some(bodies) => return Err(ast::ParseError::new(format!(
            "#deep_dive requires a single body, not {}",
            bodies.len()
        ))),
    };

    let title = match find_str_arg(&fc.args, "title") {
        Some(str) => Some(vec![ast::Inline::Text(str)]),
        None => None,
    };

    let label = find_ident_arg(&fc.args, "label");
    

    Ok(ast::Block::EnvCommon(ast::EnvCommon {
        body, 
        id: None, // Filled in by semantic pass
        label, 
        t: ast::EnvType::DeepDive(ast::DeepDive { title })
    }))

}

fn lower_example(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    println!("Example fc: {:?}", fc);
    let body = match fc.bodies.as_deref() {
        None | Some([]) => return Err(ast::ParseError::new("#example requires a body")),
        Some([single]) => single.clone(),
        Some(bodies) => return Err(ast::ParseError::new(format!(
            "#example requires a single body, not {}",
            bodies.len()
        ))),
    };

    let title = match find_str_arg(&fc.args, "title") {
        Some(str) => Some(vec![ast::Inline::Text(str)]),
        None => None,
    };

    let label = find_ident_arg(&fc.args, "label");
    
    

    Ok(ast::Block::EnvCommon(ast::EnvCommon {
        body, 
        id: None, // Filled in by semantic pass
        label, 
        t: ast::EnvType::Example(ast::Example { title })
    }))

}

/// Lowers a `#definition(term: "...", label: "...")[...]` FuncCall into
/// `Block::Definition`. Same shape as `lower_theorem` minus the `kind`
/// dispatch — there's only one flavor of definition — and `term` plays the
/// role `title` does for theorems: an optional display name pulled straight
/// out of the args, not parsed as inline content.
///
/// Body is required for the same reason as `lower_theorem`: a definition
/// with nothing defined in it isn't useful, and this is the only remaining
/// place that can reject `#definition(term: "Group")` with no body.
fn lower_definition(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    let body = match fc.bodies.as_deref() {
        None | Some([]) => return Err(ast::ParseError::new("#definition requires a body")),
        Some([single]) => single.clone(),
        Some(bodies) => return Err(ast::ParseError::new(format!(
            "#definition requires a single body, not {}",
            bodies.len()
        ))),
    };

    let term = match find_str_arg(&fc.args, "term") {
        Some(str) => Some(vec![ast::Inline::Text(str)]),
        None => None,
    };

    let label = find_ident_arg(&fc.args, "label");

    Ok(ast::Block::EnvCommon(ast::EnvCommon {
        body, 
        label, 
        id: None, // filled in by semantic pass
        t: ast::EnvType::Definition(ast::Definition {term})
    }))

}

fn lower_note(fc: ast::FuncCall) -> Result<ast::Block, ast::ParseError> {
    let body = match fc.bodies.as_deref() {
        None | Some([]) => return Err(ast::ParseError::new("#note requires a body")),
        Some([single]) => single.clone(),
        Some(bodies) => return Err(ast::ParseError::new(format!(
            "#note requires a single body, not {}",
            bodies.len()
        ))),
    };

    let title = find_str_arg(&fc.args, "title");

    Ok(ast::Block::Note(ast::Note {
        body,
        title
    }))
}


fn lower_concept(fc: ast::FuncCall) -> Result<ast::Inline, ast::ParseError> {

    let name = match find_str_arg(&fc.args, "name") {
        Some(s) => s,
        None => return Err(ast::ParseError::new("#concept requires a name argument"))
    };
    
    Ok(ast::Inline::Concept(ast::Concept {
        name,
        id: None, // NOTE: Implement this!
    }))
}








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










// ── Small arg-lookup helpers ──────────────────────────────────────────────
// Kept local to this module rather than added as methods on FuncCall/Arg
// since "find a named arg of a given type" is lowering-specific; other
// callers (parser.rs's own label lookup in parse_heading) do the equivalent
// find_map inline today rather than sharing a helper, so this follows that
// existing convention instead of introducing a new shared abstraction.

fn find_int_arg(args: &[ast::Arg], key: &str) -> Option<usize> {
    args.iter().find_map(|a| match a {
        ast::Arg::Named { key: k, value: ast::Value::Int(n) } if k == key => Some(*n as usize),
        _ => None,
    })
}

fn find_bool_arg(args: &[ast::Arg], key: &str) -> Option<bool> {
    args.iter().find_map(|a| match a {
        ast::Arg::Named { key: k, value: ast::Value::Bool(b) } if k == key => Some(*b),
        _ => None,
    })
}

fn find_ident_arg(args: &[ast::Arg], key: &str) -> Option<NodeId> {
    args.iter().find_map(|a| match a {
        ast::Arg::Named { key: k, value: ast::Value::Ident(s) } if k == key => Some(s.clone()),
        _ => None,
    })
}

fn find_str_arg(args: &[ast::Arg], key: &str) -> Option<String> {
    args.iter().find_map(|a| match a {
        ast::Arg::Named { key: k, value: ast::Value::Str(s) } if k == key => Some(s.clone()),
        _ => None,
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parser};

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
                        assert!(t.title.is_none());
                    },
                    _ => panic!("expected theorem")
                }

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
                    _ => panic!("expected theorem")
                }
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
            let doc = parser::parse(r#"#theorem(kind: "corollary", title: "Pythagoras", label: pyth)[a^2+b^2=c^2]"#).unwrap();
            let doc = lower_document(doc).expect("Document should lower");

            
            match &doc.body[0] {
                ast::Block::EnvCommon(e) => match &e.t {
                    ast::EnvType::Theorem(t) => { 
                        assert_eq!(t.kind, ast::TheoremKind::Corollary);
                        assert_eq!(t.title, Some(vec![ast::Inline::Text(String::from("Pythagoras"))]));
                        assert_eq!(e.label, Some(NodeId::new("pyth")));
                    },
                    _ => panic!("expected theorem")
                }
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
            let doc = parser::parse(r#"#definition(term: "Group", label: grp-def)[A set with an operation...]"#).unwrap();
            let doc = lower_document(doc).expect("Document should lower");

            match &doc.body[0] {
                ast::Block::EnvCommon(e) => match &e.t {
                    ast::EnvType::Definition(d) => {
                        assert_eq!(d.term, Some(vec![ast::Inline::Text(String::from("Group"))]));
                        assert_eq!(e.label, Some(NodeId::new("grp-def")));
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
                    ast::EnvType::Definition(d) => assert!(d.term.is_none()),
                    _ => panic!("expected definition"),
                },
                _ => panic!("expected definition"),
            }
        }

        #[test]
        fn definition_without_body_errors() {
            let doc = parser::parse(r#"#definition(term: "Group")"#).expect("Document should parse");
            let result = lower_document(doc);

            assert!(result.is_err());
            assert!(result.unwrap_err().message.contains("requires a body"));
        }

        #[test]
        fn test_find_bool_arg_1() {
            let arguments = vec![ast::Arg::Named { key: "ordered".to_string(), value: ast::Value::Bool(true)} ];
            match find_bool_arg(&arguments, "ordered") {
                Some(b) => assert!(b),
                None => panic!("Expected to find ordered argument. The argument is present in the test"),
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
                    ast::Block::List(l) => {
                        match &l.items[0][0] {
                            ast::Block::Paragraph(inlines) => {
                                assert!(matches!(&inlines[0], ast::Inline::Text(t) if t == "first item"));
                            }
                            other => panic!("expected paragraph in item, got {:?}", other),
                        }
                    }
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

        /// Unwraps a lowered block into its shared fields and the Example payload.
        fn example_of(block: &ast::Block) -> (&ast::EnvCommon, &ast::Example) {
            match block {
                ast::Block::EnvCommon(env) => match &env.t {
                    ast::EnvType::Example(ex) => (env, ex),
                    other => panic!("expected EnvType::Example, got {:?}", other),
                },
                other => panic!("expected Block::Env, got {:?}", other),
            }
        }

        #[test]
        fn example_lowers_into_env() {
            let doc = lowered_from("#example[Take n = 3.]");
            assert_eq!(doc.body.len(), 1);
            let (env, _) = example_of(&doc.body[0]);
            assert_eq!(env.t.type_name(), "example");
        }

        #[test]
        fn example_title_is_optional() {
            let doc = lowered_from("#example[Untitled example.]");
            let (_, ex) = example_of(&doc.body[0]);
            assert!(ex.title.is_none());
        }

        #[test]
        fn example_title_and_label_captured() {
            let doc = lowered_from("#example(label: fib-ex)[\nFirst paragraph\n\nSecond paragraph\n]");

            println!("Doc: {:?}", doc);
            
            let (env, _) = example_of(&doc.body[0]);
            assert_eq!(env.label, Some(ast::NodeId::new("fib-ex")));
            assert!(env.id.is_none(), "ids are assigned by semantic::resolve, not lowering");
        }

        #[test]
        fn example_body_is_preserved() {
            let doc = lowered_from("#example[\nFirst paragraph\n\nSecond paragraph\n]");
            let (env, _) = example_of(&doc.body[0]);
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
                    example_of(&body[0]);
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
                    example_of(&outer.body[0]);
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



}