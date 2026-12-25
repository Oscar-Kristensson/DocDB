use serde_json::{Value, json};

use crate::plot_json;
// ─────────────────────────────────────────────────────────────────────────────
// JsonGen
// ─────────────────────────────────────────────────────────────────────────────

/// Serialises a *resolved* document to a structured JSON string.
///
/// Takes a [`ResolvedDocument`] rather than a plain [`parser::ast::Document`] because
/// the web viewer needs more than syntax: it needs stable `id`s on
/// referenceable nodes (headings, `#figure`-like func calls), resolved
/// `@label` targets on every `Ref`, and the document-wide `label -> id`
/// index so it can build the link graph without re-walking the tree itself.
/// None of that exists until `semantic::resolve` has run — passing a plain
/// `parser::ast::Document` here would mean every `id`/`resolved` field is `null` and
/// the viewer has nothing to link against.
///
/// Call [`JsonGen::generate_pretty`] (or [`JsonGen::generate_compact`]) rather
/// than the trait's [`CodeGen::generate`] directly — the trait method exists
/// mainly for interface uniformity across generators; JSON is built as a
/// value tree and only serialised once at the very end.
pub struct JsonGen;

impl JsonGen {
    pub fn new() -> Self {
        Self
    }

    /// Pretty-printed JSON for the whole resolved document.
    pub fn generate_pretty(&mut self, doc: &parser::registry::ResolvedDocument) -> String {
        let root = self.doc_to_json(doc);
        serde_json::to_string_pretty(&root).unwrap_or_else(|e| format!(r#"{{"error":"{e}"}}"#))
    }

    /// Compact (single-line) JSON for the whole resolved document.
    pub fn generate_compact(&mut self, doc: &parser::registry::ResolvedDocument) -> String {
        let root = self.doc_to_json(doc);
        serde_json::to_string(&root).unwrap_or_else(|e| format!(r#"{{"error":"{e}"}}"#))
    }

    // ── Private value-tree builders ──────────────────────────────────────────

    fn doc_to_json(&mut self, doc: &parser::registry::ResolvedDocument) -> Value {
        let blocks: Vec<Value> = doc.body.iter().map(|b| self.block_to_json(b)).collect();

        // The viewer's link graph: every referenceable label mapped to its
        // stable NodeId, in one place, instead of having to re-walk `blocks`
        // hunting for `id`/`label` fields on headings and func calls.
        let symbol_table: Value = Value::Object(
            doc.symbol_table
                .iter()
                .map(|(label, id)| (label.0.clone(), json!(id.0)))
                .collect(),
        );

        json!({
            "blocks": blocks,
            "symbol_table": symbol_table,
            "errors": doc.errors,
            "outline": parser::outline::build_outline(&doc.body),
        })
    }

    fn block_to_json(&mut self, block: &parser::ast::Block) -> Value {
        match block {
            parser::ast::Block::Heading(h) => {
                let body = self.inlines_to_json(&h.body);
                json!({
                    "type":  "heading",
                    "level": h.level,
                    "body":  body,
                    "id":    h.id.as_ref().map(|n| &n.0),
                    "label": h.label,
                })
            }
            parser::ast::Block::Paragraph(inlines) => {
                json!({
                    "type": "paragraph",
                    "body": self.inlines_to_json(inlines),
                })
            }
            parser::ast::Block::CodeBlock(cb) => {
                json!({
                    "type":     "code_block",
                    "language": cb.language,
                    "content":  cb.content,
                })
            }
            parser::ast::Block::Image(img) => {
                json!({
                    "type":    "image",
                    "src":     img.src,
                    "caption": img.caption,
                    "height":  img.height,
                    "label":   img.label,
                    "id":      img.id.as_ref().map(|n| &n.0),
                })
            }

            parser::ast::Block::EnvCommon(parser::ast::EnvCommon {
                body,
                t,
                id,
                label,
                title,
            }) => {
                let body: Vec<Value> = body.iter().map(|b| self.block_to_json(b)).collect();

                // Add the data for each type
                let mut extra = match t {
                    parser::ast::EnvType::Theorem(parser::ast::Theorem { kind }) => json!({
                        // `kind` is emitted as its lowercase display name (e.g.
                        // "lemma") rather than the Rust enum variant name, so the
                        // viewer can match it against a plain string the same way
                        // it already switches on block "type" — no separate enum
                        // decoding step needed on the JS side.
                        "kind":  kind.display_name().to_lowercase(),
                        "title": title.as_ref().map(|ins| self.inlines_to_json(ins)),
                    }),

                    parser::ast::EnvType::Proof(parser::ast::Proof { of }) => json!({
                        "title": title.as_ref().map(|ins| self.inlines_to_json(ins)),
                        "of":    of.as_ref().map(|r| self.ref_to_json(r)),
                    }),

                    _ => {
                        json!({
                            "title": title.as_ref().map(|ins| self.inlines_to_json(ins)),
                        })
                    }
                };

                // Add the common data
                let obj = extra.as_object_mut().unwrap();
                obj.insert("type".into(), json!(t.type_name()));
                obj.insert("body".into(), json!(body));
                obj.insert("id".into(), json!(id.as_ref().map(|n| &n.0)));
                obj.insert("label".into(), json!(label));
                extra
            }

            parser::ast::Block::Note(note) => {
                let body: Vec<Value> = note.body.iter().map(|b| self.block_to_json(b)).collect();
                json!({
                    "type":  "note",
                    "title":  &note.title,
                    "body":   body
                })
            }
            parser::ast::Block::List(l) => self.list_to_json(l),
            parser::ast::Block::Table(t) => self.table_to_json(t),
            parser::ast::Block::FuncCall(fc) => self.func_call_to_json(fc),
            parser::ast::Block::BlockMath(bm) => self.block_math_to_json(bm),
            parser::ast::Block::Plot(p) => plot_json::plot_to_json(p),
        }
    }

    fn inlines_to_json(&mut self, inlines: &[parser::ast::Inline]) -> Value {
        Value::Array(inlines.iter().map(|i| self.inline_to_json(i)).collect())
    }

    fn inline_to_json(&mut self, inline: &parser::ast::Inline) -> Value {
        match inline {
            parser::ast::Inline::Text(s) => json!({
                "type":  "text",
                "value": s,
            }),
            parser::ast::Inline::Bold(inlines) => json!({
                "type": "bold",
                "body": self.inlines_to_json(inlines),
            }),
            parser::ast::Inline::Italic(inlines) => json!({
                "type": "italic",
                "body": self.inlines_to_json(inlines),
            }),
            parser::ast::Inline::Code(s) => json!({
                "type":  "inline_code",
                "value": s,
            }),

            parser::ast::Inline::Concept(con) => self.concept_to_json(con),
            parser::ast::Inline::Ref(r) => self.ref_to_json(r),
            parser::ast::Inline::FuncCall(fc) => self.func_call_to_json(fc),
            parser::ast::Inline::InlineMath(im) => self.inline_math_to_json(im),
        }
    }

    fn ref_to_json(&self, r: &parser::ast::Ref) -> Value {
        // `resolved` is filled in by semantic::resolve when the document
        // passed to JsonGen is a ResolvedDocument's body. Still emitted as
        // nullable since unresolved refs (see ResolvedDocument.errors) stay
        // None rather than failing the whole pass.
        let resolved_string_id = r.resolved.as_ref().map(|n| &n.0);

        json!({
            "type":     "ref",
            "label":    r.label.0,
            "resolved": resolved_string_id,
        })
    }

    fn concept_to_json(&mut self, concept: &parser::ast::Concept) -> Value {
        json!({
            "type": "concept",
            "body": concept.name,
            // Only Some once semantic::resolve has registered it in the symbol
            // table — same nullable-until-resolved pattern as Heading.id and
            // FuncCall.id, so the viewer can tell "not yet resolved" from
            // "genuinely has no id" the same way it does for those.
            "id": concept.id.as_ref().map(|n| &n.0),
        })
    }

    fn list_to_json(&mut self, list: &parser::ast::List) -> Value {
        // Each item is Vec<Block> — a mini block list, not a flat inline run.
        let items: Vec<Value> = list
            .items
            .iter()
            .map(|item_blocks| {
                let blocks: Vec<Value> =
                    item_blocks.iter().map(|b| self.block_to_json(b)).collect();
                json!({ "blocks": blocks })
            })
            .collect();

        json!({
            "type":    "list",
            "ordered": list.ordered,
            "items":   items,
        })
    }

    fn table_to_json(&mut self, table: &parser::ast::Table) -> Value {
        let rows: Vec<Value> = table
            .rows
            .iter()
            .map(|row| {
                let cells: Vec<Value> = row
                    .iter()
                    .map(|cell_blocks| {
                        let blocks: Vec<Value> =
                            cell_blocks.iter().map(|b| self.block_to_json(b)).collect();
                        json!({ "blocks": blocks })
                    })
                    .collect();
                json!({ "cells": cells })
            })
            .collect();

        json!({
            "type": "table",
            "columns": table.columns,
            "header_rows": table.header_rows,
            "rows": rows,
            "id": table.id,
            "label": table.label,
        })
    }

    fn func_call_to_json(&mut self, fc: &parser::ast::FuncCall) -> Value {
        let args: Vec<Value> = fc.args.iter().map(|a| self.arg_to_json(a)).collect();

        // bodies is Option<Vec<Vec<Block>>>
        let bodies: Value = match &fc.bodies {
            Some(list_of_blocks) => Value::Array(
                list_of_blocks
                    .iter()
                    .map(|blocks| {
                        Value::Array(blocks.iter().map(|b| self.block_to_json(b)).collect())
                    })
                    .collect(),
            ),
            None => Value::Null,
        };

        json!({
            "type": "func_call",
            "name": fc.name,
            "args": args,
            "bodies": bodies,
            // Only Some for "referenceable" functions (e.g. #figure), per
            // semantic::Resolver::maybe_register_func_call. Stays null for
            // everything else (e.g. #note), same as an un-labeled heading
            // never would be in this codebase, but func calls can be.
            "id": fc.id.as_ref().map(|n| &n.0),
        })
    }

    fn block_math_to_json(&mut self, bm: &parser::ast::Math) -> Value {
        json!({
            "type":     "block_math",
            "content":  &bm.content,
            "label":    &bm.label,
            "id":       &bm.id,
        })
    }

    fn inline_math_to_json(&mut self, im: &String) -> Value {
        json!({
            "type":     "inline_math",
            "content":    im,
        })
    }

    fn arg_to_json(&mut self, arg: &parser::ast::Arg) -> Value {
        match arg {
            parser::ast::Arg::Positional(v) => json!({
                "kind":  "positional",
                "value": self.value_to_json(v),
            }),
            parser::ast::Arg::Named { key, value } => json!({
                "kind":  "named",
                "key":   key,
                "value": self.value_to_json(value),
            }),
        }
    }

    fn value_to_json(&mut self, value: &parser::ast::Value) -> Value {
        match value {
            parser::ast::Value::Str(s) => json!({ "Str":     s }),
            parser::ast::Value::Ident(i) => json!({ "Ident":     i }),
            parser::ast::Value::Int(i) => json!({ "Int":     i }),
            parser::ast::Value::Float(f) => json!({ "Float":   f }),
            parser::ast::Value::Bool(b) => json!({ "Bool":    b }),
            parser::ast::Value::Content(blocks) => {
                let arr: Vec<Value> = blocks.iter().map(|b| self.block_to_json(b)).collect();
                json!({ "Content": arr })
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// CodeGen trait implementation
// ─────────────────────────────────────────────────────────────────────────────
//
// NOTE: CodeGen::generate takes &parser::ast::Document, not &ResolvedDocument — the
// trait is shared across generators (e.g. a future LaTeX backend) that may
// not need resolution data at all. JsonGen's *real* entry points are
// generate_pretty/generate_compact above, which take ResolvedDocument
// directly. This impl exists so JsonGen still satisfies CodeGen for any
// code that dispatches over generators uniformly; it resolves a throwaway
// copy on the fly rather than emitting ids/refs as null, so output through
// this path is still useful, just less efficient (re-resolves every call —
// prefer generate_pretty/generate_compact when you already have a
// ResolvedDocument on hand).
/*impl CodeGen for JsonGen {
    fn generate(&mut self, doc: &parser::ast::Document) -> String {
        let cloned = parser::ast::Document { body: clone_blocks(&doc.body) };
        let resolved = parser::semantic::resolve(cloned);
        self.generate_pretty(&resolved)
    }

    fn emit_heading(&mut self, h: &parser::ast::Heading) -> String {
        let body = self.inlines_to_json(&h.body);
        serde_json::to_string(&json!({
            "type":  "heading",
            "level": h.level,
            "body":  body,
            "id":    h.id.as_ref().map(|n| &n.0),
            "label": h.label,
        }))
        .unwrap_or_default()
    }

    fn emit_paragraph(&mut self, inlines: &[parser::ast::Inline]) -> String {
        serde_json::to_string(&json!({
            "type": "paragraph",
            "body": self.inlines_to_json(inlines),
        }))
        .unwrap_or_default()
    }

    fn emit_code_block(&mut self, cb: &parser::ast::CodeBlock) -> String {
        serde_json::to_string(&json!({
            "type":     "code_block",
            "language": cb.language,
            "content":  cb.content,
        }))
        .unwrap_or_default()
    }

    fn emit_list(&mut self, list: &parser::ast::List) -> String {
        serde_json::to_string(&self.list_to_json(list)).unwrap_or_default()
    }

    fn emit_text(&mut self, s: &str) -> String {
        serde_json::to_string(&json!({ "type": "text", "value": s })).unwrap_or_default()
    }

    fn emit_bold(&mut self, inlines: &[parser::ast::Inline]) -> String {
        serde_json::to_string(&json!({
            "type": "bold",
            "body": self.inlines_to_json(inlines),
        }))
        .unwrap_or_default()
    }

    fn emit_block_math(&mut self, bm: &parser::ast::Math) -> String {
        serde_json::to_string(&json!({
            "type": "block_math",
            "body": &self.block_math_to_json(bm),
        }))
        .unwrap_or_default()
    }

    fn emit_inline_math(&mut self, s: &str) -> String {
        serde_json::to_string(&json!({
            "type": "inline_math",
            "body": &self.inline_math_to_json(&s.to_string()),
        }))
        .unwrap_or_default()
    }

    fn emit_italic(&mut self, inlines: &[parser::ast::Inline]) -> String {
        serde_json::to_string(&json!({
            "type": "italic",
            "body": self.inlines_to_json(inlines),
        }))
        .unwrap_or_default()
    }

    fn emit_inline_code(&mut self, s: &str) -> String {
        serde_json::to_string(&json!({ "type": "inline_code", "value": s })).unwrap_or_default()
    }

    fn emit_ref(&mut self, r: &parser::ast::Ref) -> String {
        serde_json::to_string(&self.ref_to_json(r)).unwrap_or_default()
    }

    fn emit_func_call_block(&mut self, fc: &parser::ast::FuncCall) -> String {
        serde_json::to_string(&self.func_call_to_json(fc)).unwrap_or_default()
    }

    fn emit_func_call_inline(&mut self, fc: &parser::ast::FuncCall) -> String {
        serde_json::to_string(&self.func_call_to_json(fc)).unwrap_or_default()
    }
}

/// parser::ast::Block/Inline/etc. don't derive Clone today, so the CodeGen-trait
/// fallback path (which needs to call semantic::resolve, which takes
/// parser::ast::Document by value) hand-rolls a deep copy instead. This is only
/// exercised via the generic `CodeGen::generate` entry point — prefer
/// `generate_pretty`/`generate_compact` with an already-resolved document
/// to avoid paying for this at all.
fn clone_blocks(blocks: &[parser::ast::Block]) -> Vec<parser::ast::Block> {
    blocks.iter().map(clone_block).collect()
}

fn clone_block(block: &parser::ast::Block) -> parser::ast::Block {
    match block {
        parser::ast::Block::Heading(h) => parser::ast::Block::Heading(parser::ast::Heading {
            level: h.level,
            body: clone_inlines(&h.body),
            id: h.id.clone(),
            label: h.label.clone(),
        }),
        parser::ast::Block::Paragraph(inlines) => parser::ast::Block::Paragraph(clone_inlines(inlines)),
        parser::ast::Block::CodeBlock(cb) => parser::ast::Block::CodeBlock(parser::ast::CodeBlock {
            language: cb.language.clone(),
            content: cb.content.clone(),
        }),
        parser::ast::Block::List(l) => parser::ast::Block::List(parser::ast::List {
            ordered: l.ordered,
            items: l.items.iter().map(|item| clone_blocks(item)).collect(),
        }),
        parser::ast::Block::FuncCall(fc) => parser::ast::Block::FuncCall(clone_func_call(fc)),
        parser::ast::Block::BlockMath(m) => parser::ast::Block::BlockMath(m.clone()),
    }
}

fn clone_inlines(inlines: &[parser::ast::Inline]) -> Vec<parser::ast::Inline> {
    inlines.iter().map(clone_inline).collect()
}

fn clone_inline(inline: &parser::ast::Inline) -> parser::ast::Inline {
    match inline {
        parser::ast::Inline::Text(s) => parser::ast::Inline::Text(s.clone()),
        parser::ast::Inline::Bold(inner) => parser::ast::Inline::Bold(clone_inlines(inner)),
        parser::ast::Inline::Italic(inner) => parser::ast::Inline::Italic(clone_inlines(inner)),
        parser::ast::Inline::Code(s) => parser::ast::Inline::Code(s.clone()),
        parser::ast::Inline::InlineMath(s) => parser::ast::Inline::InlineMath(s.clone()),
        parser::ast::Inline::Ref(r) => parser::ast::Inline::Ref(parser::ast::Ref {
            label: r.label.clone(),
            resolved: r.resolved.clone(),
        }),
        parser::ast::Inline::FuncCall(fc) => parser::ast::Inline::FuncCall(clone_func_call(fc)),
    }
}

fn clone_func_call(fc: &parser::ast::FuncCall) -> parser::ast::FuncCall {
    parser::ast::FuncCall {
        name: fc.name.clone(),
        args: fc.args.iter().map(clone_arg).collect(),
        body: fc.body.as_ref().map(|b| clone_blocks(b)),
        id: fc.id.clone(),
    }
}

fn clone_arg(arg: &parser::ast::Arg) -> parser::ast::Arg {
    match arg {
        parser::ast::Arg::Positional(v) => parser::ast::Arg::Positional(clone_value(v)),
        parser::ast::Arg::Named { key, value } => parser::ast::Arg::Named {
            key: key.clone(),
            value: clone_value(value),
        },
    }
}

fn clone_value(value: &parser::ast::Value) -> parser::ast::Value {
    match value {
        parser::ast::Value::Str(s) => parser::ast::Value::Str(s.clone()),
        parser::ast::Value::Int(i) => parser::ast::Value::Int(*i),
        parser::ast::Value::Float(f) => parser::ast::Value::Float(*f),
        parser::ast::Value::Bool(b) => parser::ast::Value::Bool(*b),
        parser::ast::Value::Content(blocks) => parser::ast::Value::Content(clone_blocks(blocks)),
    }
}
*/
// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a ResolvedDocument from source text rather than hand-constructing
    /// an parser::ast::Document, so id/label/resolved fields are realistic instead of
    /// every test having to fake plausible NodeIds by hand.
    fn resolved_from(source: &str) -> parser::registry::ResolvedDocument {
        let doc = parser::parser::parse(source).expect("source should parse");
        parser::semantic::resolve(doc)
    }

    #[test]
    fn output_is_valid_json() {
        let resolved = resolved_from("#h1[Hello]\n\nSee also @hello");
        let mut generator = JsonGen::new();
        let out = generator.generate_pretty(&resolved);
        let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
        assert!(v["blocks"].is_array());
        assert!(v["symbol_table"].is_object());
        assert!(v["errors"].is_array());
    }

    #[test]
    fn heading_carries_id_and_label() {
        let resolved = resolved_from("#h1[Getting Started]");
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&resolved);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let h = &v["blocks"][0];
        assert_eq!(h["type"], "heading");
        assert_eq!(h["label"], "getting-started");
        assert!(h["id"].is_string());
    }

    #[test]
    fn ref_resolves_to_real_node_id() {
        let resolved = resolved_from("See @intro\n\n#h1[Intro]");
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&resolved);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();

        let r = &v["blocks"][0]["body"][1];
        assert_eq!(r["type"], "ref");
        assert_eq!(r["label"], "intro");
        assert!(
            r["resolved"].is_string(),
            "ref should resolve to a real NodeId, got {:?}",
            r["resolved"]
        );

        // The resolved id should match the heading's own id and the symbol table entry.
        let heading_id = &v["blocks"][1]["id"];
        assert_eq!(&r["resolved"], heading_id);
        assert_eq!(&v["symbol_table"]["intro"], heading_id);
    }

    #[test]
    fn unresolved_ref_is_null_but_surfaced_in_errors() {
        let resolved = resolved_from("See @nowhere");
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&resolved);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();

        let r = &v["blocks"][0]["body"][1];
        assert!(r["resolved"].is_null());

        let errors = v["errors"].as_array().unwrap();
        assert_eq!(errors.len(), 1);
        assert!(errors[0]["message"].as_str().unwrap().contains("@nowhere"));
    }

    #[test]
    fn referenceable_func_call_gets_id_in_symbol_table() {
        let resolved = resolved_from(r#"#figure(caption: "a cat", label: "cat-pic")[meow]"#);
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&resolved);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();

        let fc = &v["blocks"][0];
        assert_eq!(fc["type"], "func_call");
        assert_eq!(fc["name"], "figure");
        assert!(fc["id"].is_string());
        assert_eq!(&v["symbol_table"]["cat-pic"], &fc["id"]);
    }

    #[test]
    fn non_referenceable_func_call_has_null_id() {
        let resolved = resolved_from(r#"#note(type: warning)[heads up]"#);
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&resolved);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(v["blocks"][0]["id"].is_null());
    }

    #[test]
    fn code_block_round_trips_through_json() {
        let resolved = resolved_from("```rust\nlet x = 1;\n```");
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&resolved);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();

        let cb = &v["blocks"][0];
        assert_eq!(cb["type"], "code_block");
        assert_eq!(cb["language"], "rust");
        assert_eq!(cb["content"], "let x = 1;");
    }

    #[test]
    fn code_block_with_no_language_has_null_language() {
        let resolved = resolved_from("```\nplain fence\n```");
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&resolved);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();

        let cb = &v["blocks"][0];
        assert_eq!(cb["type"], "code_block");
        assert!(cb["language"].is_null());
        assert_eq!(cb["content"], "plain fence");
    }

    #[test]
    fn inline_code_is_not_parsed_as_formatting() {
        // content inside `...` must come through raw — *this* would otherwise
        // look like a Bold token if the fence weren't lexed as one raw span.
        let resolved = resolved_from("Use `*not bold*` here");
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&resolved);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();

        let inline = &v["blocks"][0]["body"][1];
        assert_eq!(inline["type"], "inline_code");
        assert_eq!(inline["value"], "*not bold*");
    }

    fn lowered_resolved_from(source: &str) -> parser::registry::ResolvedDocument {
        let doc = parser::parser::parse(source).expect("source should parse");
        let doc = parser::lower::lower_document(doc).expect("document should lower");
        parser::semantic::resolve(doc)
    }

    #[test]
    fn plot_emits_spec_with_expression_tree() {
        let resolved = lowered_resolved_from(
            "#plot(xmin: 0, xmax: 6, caption: \"Sq\", label: sq-plot)[\n#curve(expr: \"x^2\", color: blue, dashed: true)\n]",
        );
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&resolved);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();

        let p = &v["blocks"][0];
        assert_eq!(p["type"], "plot");
        assert_eq!(p["caption"], "Sq");
        assert_eq!(p["label"], "sq-plot");
        assert_eq!(p["x"]["min"], 0.0);
        assert_eq!(p["x"]["max"], 6.0);

        let s = &p["series"][0];
        assert_eq!(s["kind"], "function");
        assert_eq!(s["expr_str"], "x^2");
        assert_eq!(s["expr"]["op"], "bin");
        assert_eq!(s["expr"]["operator"], "^");
        assert_eq!(s["expr"]["left"]["name"], "x");
        assert_eq!(s["style"]["color"], "#1f77b4");
        assert_eq!(s["style"]["dash"], "dashed");
        assert!(
            s["style"]["opacity"].is_null(),
            "unset style fields are omitted"
        );
    }

    #[test]
    fn plot_params_and_points_round_trip() {
        let resolved = lowered_resolved_from(
            "#plot[\n#param(name: \"a\", min: 0, max: 3, default: 1)\n#curve(expr: \"a*x\", from: 0, to: 1)\n#points(points: \"0,0; 1,2\")\n]",
        );
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&resolved);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();

        let p = &v["blocks"][0];
        assert_eq!(p["params"][0]["name"], "a");
        assert_eq!(p["params"][0]["default"], 1.0);
        assert_eq!(p["series"][0]["domain"][1], 1.0);
        assert_eq!(p["series"][1]["kind"], "points");
        assert_eq!(p["series"][1]["points"][1][1], 2.0);
        assert_eq!(p["series"][1]["style"]["marker"], "circle");
    }
}
