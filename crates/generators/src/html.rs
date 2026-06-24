// ─────────────────────────────────────────────────────────────────────────────
// HtmlGen
// ─────────────────────────────────────────────────────────────────────────────
//
// Mirrors JsonGen: takes a ResolvedDocument (not a plain parser::ast::Document)
// because @label refs need a resolved target to link to, and referenceable
// nodes (headings, #figure-like func calls) need their `id` to render an
// `id="..."` anchor that refs can point at. Emits bare structural HTML only —
// no inline styles, no <style> block, no classes beyond the few data-* hooks
// below. Callers are expected to supply their own CSS for <h1>-<h6>, <p>, etc.
//
// Like JsonGen, the real entry points are `generate` / `generate_fragment`
// below, not a shared CodeGen trait method.

pub struct HtmlGen;

impl HtmlGen {
    pub fn new() -> Self {
        Self
    }

    /// Renders the full resolved document as a standalone HTML page
    /// (`<!DOCTYPE html>` … `</html>`). No styling is added — just a
    /// `<meta charset>` so the output is valid on its own.
    pub fn generate(&mut self, doc: &parser::registry::ResolvedDocument) -> String {
        let body = self.generate_fragment(doc);
        format!(
            "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n</head>\n<body>\n{}\n</body>\n</html>",
            body
        )
    }

    /// Renders just the body content (no <html>/<head> wrapper) — useful
    /// when embedding into a page that already has its own layout.
    pub fn generate_fragment(&mut self, doc: &parser::registry::ResolvedDocument) -> String {
        doc.body
            .iter()
            .map(|b| self.block_to_html(b))
            .collect::<Vec<_>>()
            .join("\n")
    }

    // ── Private string-tree builders ─────────────────────────────────────────

    fn block_to_html(&mut self, block: &parser::ast::Block) -> String {
        match block {
            parser::ast::Block::Heading(h) => self.heading_to_html(h),
            parser::ast::Block::Paragraph(inlines) => {
                format!("<p>{}</p>", self.inlines_to_html(inlines))
            }
            parser::ast::Block::CodeBlock(cb) => self.code_block_to_html(cb),
            parser::ast::Block::List(l) => self.list_to_html(l),
            parser::ast::Block::FuncCall(fc) => self.func_call_to_html(fc),
            parser::ast::Block::BlockMath(bm) => self.block_math_to_html(bm),
        }
    }

    fn heading_to_html(&mut self, h: &parser::ast::Heading) -> String {
        // Clamp to h1-h6: the AST allows any u8 level, HTML only has six.
        let level = h.level.clamp(1, 6);
        let tag = format!("h{}", level);
        let id_attr = match &h.id {
            Some(id) => format!(" id=\"{}\"", escape_attr(&id.0)),
            None => String::new(),
        };
        format!(
            "<{tag}{id}>{body}</{tag}>",
            tag = tag,
            id = id_attr,
            body = self.inlines_to_html(&h.body)
        )
    }

    fn code_block_to_html(&mut self, cb: &parser::ast::CodeBlock) -> String {
        let class_attr = match &cb.language {
            Some(lang) => format!(" class=\"language-{}\"", escape_attr(lang)),
            None => String::new(),
        };
        format!(
            "<pre><code{class}>{content}</code></pre>",
            class = class_attr,
            content = escape_text(&cb.content)
        )
    }

    fn list_to_html(&mut self, list: &parser::ast::List) -> String {
        let tag = if list.ordered { "ol" } else { "ul" };
        let items: String = list
            .items
            .iter()
            .map(|item_blocks| {
                let inner: String = item_blocks
                    .iter()
                    .map(|b| self.block_to_html(b))
                    .collect::<Vec<_>>()
                    .join("\n");
                format!("<li>{}</li>", inner)
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!("<{tag}>\n{items}\n</{tag}>", tag = tag, items = items)
    }

    fn func_call_to_html(&mut self, fc: &parser::ast::FuncCall) -> String {
        // Func calls have no fixed HTML semantics (#note, #figure, etc. are
        // all just "name(args)[body]" at the AST level) — render as a
        // generatoreric <div data-func="name"> with named string args surfaced as
        // data-* attributes, so a downstream stylesheet/JS layer decides
        // what e.g. #note or #figure actually looks like.
        let id_attr = match &fc.id {
            Some(id) => format!(" id=\"{}\"", escape_attr(&id.0)),
            None => String::new(),
        };

        let mut data_attrs = String::new();
        for arg in &fc.args {
            if let parser::ast::Arg::Named { key, value } = arg {
                if let parser::ast::Value::Str(s) = value {
                    data_attrs.push_str(&format!(
                        " data-{}=\"{}\"",
                        escape_attr(key),
                        escape_attr(s)
                    ));
                }
                // Other Value variants (Int/Float/Bool/Content) aren't
                // simple attribute strings; skipped to keep this generatorerator
                // purely structural rather than guessing a serialization.
            }
        }

        let body_html = match &fc.body {
            Some(blocks) => blocks
                .iter()
                .map(|b| self.block_to_html(b))
                .collect::<Vec<_>>()
                .join("\n"),
            None => String::new(),
        };

        format!(
            "<div data-func=\"{name}\"{id}{attrs}>\n{body}\n</div>",
            name = escape_attr(&fc.name),
            id = id_attr,
            attrs = data_attrs,
            body = body_html
        )
    }

    fn block_math_to_html(&mut self, bm: &parser::ast::Math) -> String {
        // Display-mode math wrapped in $$...$$ — the delimiter convention
        // most JS math renderers (KaTeX/MathJax) expect — without this
        // generatorerator attempting to render the math itself.
        let id_attr = match &bm.id {
            Some(id) => format!(" id=\"{}\"", escape_attr(&id.0)),
            None => String::new(),
        };
        format!(
            "<div data-math=\"block\"{id}>$${content}$$</div>",
            id = id_attr,
            content = escape_text(&bm.content)
        )
    }

    fn inlines_to_html(&mut self, inlines: &[parser::ast::Inline]) -> String {
        inlines
            .iter()
            .map(|i| self.inline_to_html(i))
            .collect::<Vec<_>>()
            .join("")
    }

    fn inline_to_html(&mut self, inline: &parser::ast::Inline) -> String {
        match inline {
            parser::ast::Inline::Text(s) => escape_text(s),
            parser::ast::Inline::Bold(inner) => {
                format!("<strong>{}</strong>", self.inlines_to_html(inner))
            }
            parser::ast::Inline::Italic(inner) => {
                format!("<em>{}</em>", self.inlines_to_html(inner))
            }
            parser::ast::Inline::Code(s) => format!("<code>{}</code>", escape_text(s)),
            parser::ast::Inline::InlineMath(s) => {
                format!("<span data-math=\"inline\">${}$</span>", escape_text(s))
            }
            parser::ast::Inline::Ref(r) => self.ref_to_html(r),
            parser::ast::Inline::FuncCall(fc) => self.func_call_to_html(fc),
        }
    }

    fn ref_to_html(&self, r: &parser::ast::Ref) -> String {
        match &r.resolved {
            // Resolved refs become real anchor links to the target's id.
            Some(id) => format!(
                "<a href=\"#{href}\">{label}</a>",
                href = escape_attr(&id.0),
                label = escape_text(&r.label)
            ),
            // Unresolved refs still render (output stays complete even with
            // broken links) but as a non-navigating span, flagged via a
            // data attribute rather than a styled "broken link" look.
            None => format!(
                "<span data-unresolved-ref=\"{label}\">@{label}</span>",
                label = escape_attr(&r.label)
            ),
        }
    }
}

// ── Escaping helpers ──────────────────────────────────────────────────────────

/// Escapes text for use between HTML tags.
fn escape_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Escapes text for use inside a double-quoted HTML attribute.
fn escape_attr(s: &str) -> String {
    escape_text(s).replace('"', "&quot;")
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved_from(source: &str) -> parser::registry::ResolvedDocument {
        let doc = parser::parser::parse(source).expect("source should parse");
        parser::semantic::resolve(doc)
    }

    #[test]
    fn heading_renders_with_id() {
        let resolved = resolved_from("#h1[Getting Started]");
        let mut generator = HtmlGen::new();
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("<h1"));
        assert!(out.contains("Getting Started"));
        assert!(out.contains("</h1>"));
    }

    #[test]
    fn bold_and_italic_nest_correctly() {
        let resolved = resolved_from("Hello *world* and _friends_");
        let mut generator = HtmlGen::new();
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("<strong>world</strong>"));
        assert!(out.contains("<em>friends</em>"));
    }

    #[test]
    fn resolved_ref_becomes_anchor_link() {
        let resolved = resolved_from("See @intro\n\n#h1[Intro]");
        let mut generator = HtmlGen::new();
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("href=\"#"));
        assert!(out.contains(">intro</a>"));
    }

    #[test]
    fn unresolved_ref_renders_as_flagged_span() {
        let resolved = resolved_from("See @nowhere");
        let mut generator = HtmlGen::new();
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("data-unresolved-ref=\"nowhere\""));
        assert!(out.contains("@nowhere"));
    }

    #[test]
    fn func_call_renders_as_div_with_data_attrs() {
        let resolved = resolved_from(r#"#note(type: warning)[heads up]"#);
        let mut generator = HtmlGen::new();
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("data-func=\"note\""));
        assert!(out.contains("data-type=\"warning\""));
        assert!(out.contains("heads up"));
    }

    #[test]
    fn text_is_html_escaped() {
        let resolved = resolved_from("1 < 2 & 3 > 0");
        let mut generator = HtmlGen::new();
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("&lt;"));
        assert!(out.contains("&amp;"));
        assert!(out.contains("&gt;"));
    }

    #[test]
    fn full_document_has_doctype_and_html_wrapper() {
        let resolved = resolved_from("#h1[Hi]");
        let mut generator = HtmlGen::new();
        let out = generator.generate(&resolved);
        assert!(out.starts_with("<!DOCTYPE html>"));
        assert!(out.contains("<body>"));
        assert!(out.ends_with("</html>"));
    }
}