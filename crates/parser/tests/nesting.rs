#[cfg(test)]
mod tests {

use parser::ast::{self, Block, Document, NodeId};


// parser/src/lib.rs
pub fn compile_str(src: &str) -> parser::registry::ResolvedDocument {
    let doc = parser::parser::parse(src).expect("parse");
    let doc = parser::lower::lower_document(doc).expect("lower");
    parser::semantic::resolve(doc)
    
}

fn lowered(src: &str) -> Document {
    let doc = parser::parser::parse(src).expect("parse");
    parser::lower::lower_document(doc).expect("lower")
}

fn has_label(r: &parser::registry::ResolvedDocument, l: &str) -> bool {
    r.symbol_table.keys().any(|k| k.0 == l)
}

// ── Lowering reaches inside theorems / definitions ───────────────────────────

#[test]
fn figure_inside_theorem_is_lowered_to_image() {
    let doc = lowered("#theorem[\n#figure_img(src: \"a.png\", caption: \"x\")\n]");
    match &doc.body[0] {
        Block::EnvCommon(e) => match &e.t {
            ast::EnvType::Theorem(_) => assert!(
                e.body.iter().any(|b| matches!(b, Block::Image(_))),
                "got {:?}",
                e.body
            ),
            _ => panic!("expected Theorem, got {:?}", e),
        },
        other => panic!("expected EnvCommon, got {:?}", other),
    }
}

#[test]
fn table_inside_definition_is_lowered() {
    let doc = lowered("#definition(term: \"Pair\")[\n#table(columns: 2)[a][b]\n]");
    match &doc.body[0] {
        Block::EnvCommon(e) => match &e.t {
            ast::EnvType::Definition(_) => assert!(
                e.body.iter().any(|b| matches!(b, Block::Table(_)))
            ),
            _ => panic!("expected Definition, got {:?}", e),
        },
        other => panic!("expected EnvCommon, got {:?}", other),
    }
}

#[test]
fn theorem_nested_in_theorem_is_lowered() {
    let doc = lowered("#theorem(label: outer)[\n#theorem(kind: \"lemma\", label: inner)[helper]\n]");
    match &doc.body[0] {
        Block::EnvCommon(e) => match &e.t {
            ast::EnvType::Theorem(_) => assert!(
                e.body.iter().any(|b| matches!(
                    b,
                    Block::EnvCommon(ast::EnvCommon {
                        t: ast::EnvType::Theorem(_),
                        ..
                    })
                ))
            ),
            _ => panic!("expected Theorem, got {:?}", e),
        },
        other => panic!("expected EnvCommon, got {:?}", other),
    }
}

#[test]
fn figure_inside_table_cell_is_lowered() {
    let doc = lowered("#table(columns: 1)[\n#figure_img(src: \"a.png\")\n]");
    match &doc.body[0] {
        Block::Table(t) => assert!(matches!(t.rows[0][0][0], Block::Image(_))),
        other => panic!("expected Table, got {:?}", other),
    }
}

#[test]
fn theorem_inside_generic_func_call_is_lowered() {
    let doc = lowered("#test_func[\n#theorem[x]\n]");
    match &doc.body[0] {
        Block::FuncCall(fc) => {
            let inner = &fc.bodies.as_ref().unwrap()[0];
            assert!(matches!(
                &inner[0],
                Block::EnvCommon(ast::EnvCommon {
                    t: ast::EnvType::Theorem(_),
                    ..
                })
            ));
        }
        other => panic!("expected FuncCall, got {:?}", other),
    }
}

#[test]
fn bad_figure_inside_theorem_still_errors() {
    // Missing src must surface even when buried in a theorem body.
    let doc = parser::parser::parse("#theorem[\n#figure_img(caption: \"x\")\n]").unwrap();
    assert!(parser::lower::lower_document(doc).unwrap_err().message.contains("src"));
}

// ── Symbols & refs across nested nodes ───────────────────────────────────────

#[test]
fn nested_figure_label_is_registered() {
    let r = compile_str("#theorem[\n#figure_img(src: \"a.png\", label: fig-a)\n]");
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(has_label(&r, "fig-a"));
}

#[test]
fn theorem_and_its_nested_figure_both_get_distinct_ids() {
    let r = compile_str(
        "#theorem(label: thm)[\n#figure_img(src: \"a.png\", label: fig-a)\n]");
    eprintln!("Doc: {:?}", r.symbol_table);
    let thm = &r.symbol_table.get(&NodeId::new("thm")).unwrap().0; // line 98
    let fig = &r.symbol_table.get(&NodeId::new("fig-a")).unwrap().0;
    assert_ne!(thm, fig);
}

#[test]
fn ref_inside_theorem_resolves_to_later_figure() {
    let r = compile_str(
        "#theorem[\nBy @fig-a we see it.\n]\n\n#figure_img(src: \"a.png\", label: fig-a)");
    assert!(r.errors.is_empty(), "{:?}", r.errors);
}

#[test]
fn theorem_and_definition_reference_each_other() {
    let r = compile_str(
        "#definition(term: \"G\", label: def-g)[Used in @thm-g]\n\n\
         #theorem(label: thm-g)[Relies on @def-g]");
    assert!(r.errors.is_empty(), "{:?}", r.errors);
}

#[test]
fn ref_inside_table_cell_inside_theorem_resolves() {
    let r = compile_str(
        "#theorem[\n#table(columns: 1)[see @def-a]\n]\n\n#definition(label: def-a)[x]");
    println!("symbol_table: {:?}", r.symbol_table);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
}

#[test]
fn duplicate_label_across_nesting_levels_is_reported() {
    let r = compile_str(
        "#theorem(label: dup)[\n#figure_img(src: \"a.png\", label: dup)\n]");
    assert!(r.errors.iter().any(|e| e.message.contains("duplicate label")));
}

#[test]
fn unresolved_ref_in_nested_body_is_collected_not_fatal() {
    let r = compile_str("#theorem[\nsee @ghost\n]");
    assert_eq!(r.errors.len(), 1);
    assert!(r.errors[0].message.contains("@ghost"));
    assert_eq!(r.body.len(), 1);
}

}