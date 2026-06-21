use serde_json::{json, Value};

use crate::cgen::CodeGen;

// ─────────────────────────────────────────────────────────────────────────────
// JsonGen
// ─────────────────────────────────────────────────────────────────────────────

/// Serialises a parsed document to a structured JSON string.
///
/// Call [`JsonGen::generate_pretty`] (or [`JsonGen::generate_compact`]) rather
/// than the trait's [`CodeGen::generate`] directly — the trait method returns
/// an empty string as a side-effect; JSON is built as a value tree and only
/// serialised once at the very end.
pub struct JsonGen;

impl JsonGen {
    pub fn new() -> Self {
        Self
    }

    /// Pretty-printed JSON for the whole document.
    pub fn generate_pretty(&mut self, doc: &parser::ast::Document) -> String {
        let root = self.doc_to_json(doc);
        serde_json::to_string_pretty(&root)
            .unwrap_or_else(|e| format!(r#"{{"error":"{e}"}}"#))
    }

    /// Compact (single-line) JSON for the whole document.
    pub fn generate_compact(&mut self, doc: &parser::ast::Document) -> String {
        let root = self.doc_to_json(doc);
        serde_json::to_string(&root)
            .unwrap_or_else(|e| format!(r#"{{"error":"{e}"}}"#))
    }

    // ── Private value-tree builders ──────────────────────────────────────────

    fn doc_to_json(&mut self, doc: &parser::ast::Document) -> Value {
        let blocks: Vec<Value> = doc.body.iter().map(|b| self.block_to_json(b)).collect();
        json!({ "blocks": blocks })
    }

    fn block_to_json(&mut self, block: &parser::ast::Block) -> Value {
        match block {
            parser::ast::Block::Heading(h) => {
                let body = self.inlines_to_json(&h.body);
                json!({
                    "type":  "heading",
                    "level": h.level,
                    "body":  body,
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
            parser::ast::Block::List(l) => self.list_to_json(l),
            parser::ast::Block::FuncCall(fc) => self.func_call_to_json(fc),
            parser::ast::Block::BlockMath(bm) => self.block_math_to_json(bm),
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
            parser::ast::Inline::Ref(r) => self.ref_to_json(r),
            parser::ast::Inline::FuncCall(fc) => self.func_call_to_json(fc),
            parser::ast::Inline::InlineMath(im) => self.inline_math_to_json(im),
        }
    }

    fn ref_to_json(&self, r: &parser::ast::Ref) -> Value {
        // `resolved` is an Option<NodeId>; serialise the inner String when present.
        let resolved = r.resolved.as_ref().map(|n| n);

        let resolved_string_id = match resolved {
            Some(value) => Some(&value.0),
            None => None,
        };

        json!({
            "type":     "ref",
            "label":    r.label,
            "resolved": resolved_string_id,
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

    fn func_call_to_json(&mut self, fc: &parser::ast::FuncCall) -> Value {
        let args: Vec<Value> = fc.args.iter().map(|a| self.arg_to_json(a)).collect();

        // body is Option<Vec<Block>>
        let body: Value = match &fc.body {
            Some(blocks) => {
                Value::Array(blocks.iter().map(|b| self.block_to_json(b)).collect())
            }
            None => Value::Null,
        };

        json!({
            "type": "func_call",
            "name": fc.name,
            "args": args,
            "body": body,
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
            parser::ast::Value::Str(s)     => json!({ "Str":     s }),
            parser::ast::Value::Int(i)     => json!({ "Int":     i }),
            parser::ast::Value::Float(f)   => json!({ "Float":   f }),
            parser::ast::Value::Bool(b)    => json!({ "Bool":    b }),
            parser::ast::Value::Content(blocks) => {
                let arr: Vec<Value> =
                    blocks.iter().map(|b| self.block_to_json(b)).collect();
                json!({ "Content": arr })
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// CodeGen trait implementation
// ─────────────────────────────────────────────────────────────────────────────

impl CodeGen for JsonGen {
    // The trait's default `generate` concatenates emit_block strings, which
    // isn't what we want. Override it to return proper JSON directly.
    fn generate(&mut self, doc: &parser::ast::Document) -> String {
        self.generate_pretty(doc)
    }

    fn emit_heading(&mut self, h: &parser::ast::Heading) -> String {
        let body = self.inlines_to_json(&h.body);
        serde_json::to_string(&json!({
            "type":  "heading",
            "level": h.level,
            "body":  body,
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

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use parser::ast::*;

    fn sample_doc() -> Document {
        Document {
            body: vec![
                // = Hello *world*
                Block::Heading(Heading {
                    level: 1,
                    body: vec![
                        Inline::Text("Hello ".into()),
                        Inline::Bold(vec![Inline::Text("world".into())]),
                    ],
                }),
                // A paragraph with a ref
                Block::Paragraph(vec![
                    Inline::Text("See also ".into()),
                    Inline::Ref(Ref {
                        label: "intro".into(),
                        resolved: None,
                    }),
                ]),
                // ```rust\nfn main() {}\n```
                Block::CodeBlock(CodeBlock {
                    language: Some("rust".into()),
                    content: "fn main() {}".into(),
                }),
                // unordered list, each item is Vec<Block>
                Block::List(List {
                    ordered: false,
                    items: vec![
                        vec![Block::Paragraph(vec![Inline::Text("Item one".into())])],
                        vec![Block::Paragraph(vec![Inline::Text("Item two".into())])],
                    ],
                }),
                // #figure(caption: "A caption")[Some content]
                Block::FuncCall(FuncCall {
                    name: "figure".into(),
                    args: vec![Arg::Named {
                        key: "caption".into(),
                        value: parser::ast::Value::Str("A caption".into()),
                    }],
                    body: Some(vec![Block::Paragraph(vec![Inline::Text(
                        "Some content".into(),
                    )])]),
                }),
            ],
        }
    }

    #[test]
    fn output_is_valid_json() {
        let mut generator = JsonGen::new();
        let out = generator.generate_pretty(&sample_doc());
        let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
        assert_eq!(v["blocks"].as_array().unwrap().len(), 5);
    }

    #[test]
    fn heading_fields() {
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&sample_doc());
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let h = &v["blocks"][0];
        assert_eq!(h["type"], "heading");
        assert_eq!(h["level"], 1);
        assert_eq!(h["body"][0]["type"], "text");
        assert_eq!(h["body"][0]["value"], "Hello ");
        assert_eq!(h["body"][1]["type"], "bold");
        assert_eq!(h["body"][1]["body"][0]["value"], "world");
    }

    #[test]
    fn ref_label_and_resolved() {
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&sample_doc());
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let r = &v["blocks"][1]["body"][1];
        assert_eq!(r["type"], "ref");
        assert_eq!(r["label"], "intro");
        assert!(r["resolved"].is_null());
    }

    #[test]
    fn code_block_fields() {
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&sample_doc());
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let cb = &v["blocks"][2];
        assert_eq!(cb["type"], "code_block");
        assert_eq!(cb["language"], "rust");
        assert_eq!(cb["content"], "fn main() {}");
    }

    #[test]
    fn list_items_are_block_arrays() {
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&sample_doc());
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let list = &v["blocks"][3];
        assert_eq!(list["type"], "list");
        assert_eq!(list["ordered"], false);
        // Each item has a "blocks" array
        assert_eq!(list["items"][0]["blocks"][0]["type"], "paragraph");
    }

    #[test]
    fn func_call_named_arg_and_body() {
        let mut generator = JsonGen::new();
        let out = generator.generate_compact(&sample_doc());
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let fc = &v["blocks"][4];
        assert_eq!(fc["type"], "func_call");
        assert_eq!(fc["name"], "figure");
        assert_eq!(fc["args"][0]["kind"], "named");
        assert_eq!(fc["args"][0]["key"], "caption");
        assert_eq!(fc["args"][0]["value"]["Str"], "A caption");
        // body is a non-null array
        assert!(fc["body"].is_array());
        assert_eq!(fc["body"][0]["type"], "paragraph");
    }

    #[test]
    fn trait_generate_returns_json() {
        let mut generator = JsonGen::new();
        let out = generator.generate(&sample_doc()); // calls overridden generate()
        let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
        assert!(v["blocks"].is_array());
    }
}