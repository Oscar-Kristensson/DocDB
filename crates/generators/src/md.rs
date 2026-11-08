pub struct MarkdownGen;

impl MarkdownGen {
    pub fn generate(&mut self, doc: &parser::registry::ResolvedDocument) -> String {
        let mut out = String::new();
        for block in &doc.body {
            out.push_str(&self.emit_block(block));
        }
        out
    }

    // Blocks
    fn emit_block(&mut self, block: &parser::ast::Block) -> String {
        match block {
            parser::ast::Block::Heading(h) => self.emit_heading(h),
            parser::ast::Block::Paragraph(ins) => self.emit_paragraph(ins),
            parser::ast::Block::CodeBlock(cb) => self.emit_code_block(cb),
            parser::ast::Block::List(l) => self.emit_list(l),
            parser::ast::Block::Table(t) => self.emit_table(t),
            parser::ast::Block::FuncCall(fc) => self.emit_func_call_block(fc),
            parser::ast::Block::BlockMath(bm) => self.emit_block_math(bm),
            parser::ast::Block::Image(img) => self.emit_image(img),
            parser::ast::Block::EnvCommon(e) => self.emit_env(e), // ← new
            parser::ast::Block::Note(note) => self.emit_note(note), // ← new
        }
    }

    // Inlines
    fn emit_inline(&mut self, inline: &parser::ast::Inline) -> String {
        match inline {
            parser::ast::Inline::Text(s) => self.emit_text(s),
            parser::ast::Inline::Bold(ins) => self.emit_bold(ins),
            parser::ast::Inline::Italic(ins) => self.emit_italic(ins),
            parser::ast::Inline::Code(s) => self.emit_inline_code(s),
            parser::ast::Inline::Ref(r) => self.emit_ref(r),
            parser::ast::Inline::FuncCall(fc) => self.emit_func_call_inline(fc),
            parser::ast::Inline::InlineMath(im) => self.emit_inline_math(im),
            _ => String::from("Implement others!"),
        }
    }

    fn emit_func_call_block(&mut self, _: &parser::ast::FuncCall) -> String {
        String::new() // silently skip unknown calls by default
    }
    fn emit_func_call_inline(&mut self, _: &parser::ast::FuncCall) -> String {
        String::new()
    }

    fn emit_inlines(&mut self, inlines: &[parser::ast::Inline]) -> String {
        inlines.iter().map(|i| self.emit_inline(i)).collect()
    }

    fn emit_heading(&mut self, h: &parser::ast::Heading) -> String {
        let prefix = "#".repeat(h.level as usize);
        let body = self.emit_inlines(&h.body);
        // Headings render with an explicit {#slug} anchor when a label is
        // known (filled in by semantic::resolve), so emit_ref's `#{label}`
        // links actually land somewhere. Most Markdown renderers (e.g.
        // GitHub, kramdown, pandoc) auto-slugify headings already, but this
        // makes the anchor match our own label exactly rather than relying
        // on the renderer's slugification agreeing with ours.
        match &h.label {
            Some(label) => format!("{} {} {{#{}}}\n\n", prefix, body, label.0),
            None => format!("{} {}\n\n", prefix, body),
        }
    }

    fn emit_paragraph(&mut self, inlines: &[parser::ast::Inline]) -> String {
        format!("{}\n\n", self.emit_inlines(inlines))
    }

    fn emit_code_block(&mut self, cb: &parser::ast::CodeBlock) -> String {
        let lang = cb.language.as_deref().unwrap_or("");
        format!("```{}\n{}\n```\n\n", lang, cb.content)
    }

    fn emit_list(&mut self, list: &parser::ast::List) -> String {
        list.items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let content = item.iter().map(|b| self.emit_block(b)).collect::<String>();
                if list.ordered {
                    format!("{}. {}", i + 1, content)
                } else {
                    format!("- {}", content)
                }
            })
            .collect()
    }

    fn emit_table(&mut self, table: &parser::ast::Table) -> String {
        let mut lines = Vec::new();

        for (row_idx, row) in table.rows.iter().enumerate() {
            let cell_strings: Vec<String> = row
                .iter()
                .map(|cell| cell.iter().map(|b| self.emit_block(b)).collect::<String>())
                .collect();

            lines.push(format!("| {} |", cell_strings.join(" | ")));

            // Insert Markdown table header divider after the last header row
            if table.header_rows > 0 && row_idx + 1 == table.header_rows {
                let divider = vec!["---"; table.columns].join(" | ");
                lines.push(format!("| {} |", divider));
            }
        }

        lines.join("\n")
    }

    fn emit_env(&mut self, e: &parser::ast::EnvCommon) -> String {
        let body: String = e.body.iter().map(|b| self.emit_block(b)).collect();

        let anchor = match &e.label {
            Some(label) => format!(" {{#{}}}", label.0),
            None => String::new(),
        };

        let blockquoted_body = body
            .lines()
            .map(|line| {
                if line.is_empty() {
                    ">".to_string()
                } else {
                    format!("> {}", line)
                }
            })
            .collect::<Vec<_>>()
            .join("\n");

        match &e.t {
            parser::ast::EnvType::Theorem(th) => {
                self.emit_theorem(e, th, &anchor, &blockquoted_body)
            }
            parser::ast::EnvType::Proof(p) => self.emit_proof(e, p, &anchor, &blockquoted_body),
            _ => self.emit_generic_env(e, &anchor, &blockquoted_body),
        }
    }

    /// Renders as a bold heading line ("**Theorem.**" / "**Theorem
    /// (Pythagoras).**") followed by the body blocks, blockquoted the way
    /// LaTeX's amsthm environments visually set themselves apart from
    /// surrounding prose. Gets the same `{#label}` anchor treatment as
    /// `emit_heading` so `@refs` to a theorem land somewhere, for renderers
    /// that support kramdown-style IALs (plain CommonMark/GitHub will just
    /// ignore the trailing `{#...}` text, same caveat as headings/images).
    fn emit_theorem(
        &mut self,
        e: &parser::ast::EnvCommon,
        t: &parser::ast::Theorem,
        anchor: &String,
        body: &String,
    ) -> String {
        let heading_text = match &e.title {
            Some(title) => format!("{} ({})", t.kind.display_name(), self.emit_inlines(title)),
            None => t.kind.display_name().to_string(),
        };

        format!("> **{}.**{}\n>\n{}\n\n", heading_text, anchor, body)
    }

    /// "**Proof.**", "**Proof of [pyth](#pyth).**", or with a title,
    /// "**Proof of [pyth](#pyth) (Short version).**". emit_ref already
    /// degrades an unresolved target to inline code, so a dangling `of:`
    /// is still visible in the output.
    fn emit_proof(
        &mut self,
        e: &parser::ast::EnvCommon,
        p: &parser::ast::Proof,
        anchor: &String,
        body: &String,
    ) -> String {
        let mut heading_text = String::from("Proof");
        if let Some(r) = &p.of {
            heading_text.push_str(&format!(" of {}", self.emit_ref(r)));
        }
        if let Some(title) = &e.title {
            heading_text.push_str(&format!(" ({})", self.emit_inlines(title)));
        }

        format!("> **{}.**{}\n>\n{}\n\n", heading_text, anchor, body)
    }

    fn emit_generic_env(
        &mut self,
        e: &parser::ast::EnvCommon,
        anchor: &String,
        body: &String,
    ) -> String {
        let display_name = e.t.display_name();

        let heading_text = match &e.title {
            Some(title) => format!("{display_name} ({})", self.emit_inlines(title)),
            None => display_name.to_string(),
        };

        format!("> **{}.**{}\n>\n{}\n\n", heading_text, anchor, body)
    }

    fn emit_note(&mut self, note: &parser::ast::Note) -> String {
        let heading_text = match &note.title {
            Some(str) => format!("Note ({})", str),
            None => "Note".to_string(),
        };

        let body: String = note.body.iter().map(|b| self.emit_block(b)).collect();

        let blockquoted_body = body
            .lines()
            .map(|line| {
                if line.is_empty() {
                    ">".to_string()
                } else {
                    format!("> {}", line)
                }
            })
            .collect::<Vec<_>>()
            .join("\n");

        if blockquoted_body.is_empty() {
            format!("> **{}.**\n\n", heading_text)
        } else {
            format!("> **{}.**\n{}\n\n", heading_text, blockquoted_body)
        }
    }

    fn emit_text(&mut self, s: &str) -> String {
        s.to_string()
    }
    fn emit_bold(&mut self, ins: &[parser::ast::Inline]) -> String {
        format!("**{}**", self.emit_inlines(ins))
    }
    fn emit_italic(&mut self, ins: &[parser::ast::Inline]) -> String {
        format!("_{}_", self.emit_inlines(ins))
    }
    fn emit_inline_code(&mut self, s: &str) -> String {
        format!("`{}`", s)
    }

    fn emit_ref(&mut self, r: &parser::ast::Ref) -> String {
        // `resolved` is filled in by semantic::resolve (see Resolver::resolve_inlines).
        // We key navigation off `r.label` either way — per the "label is the
        // permanent identity" decision, there's no separate NodeId to render.
        // What `resolved` tells us is only: did this label actually exist
        // anywhere in the document. A dangling @ref (resolved == None) still
        // needs to produce *something* rather than a silent identical-looking
        // link to nowhere, since plain Markdown has no equivalent of the
        // JSON generator's `errors` array to flag it out-of-band.
        match r.resolved {
            Some(_) => format!("[{}](#{})", r.label.0, r.label.0),
            None => format!("`@{}`", r.label.0),
        }
    }

    fn emit_block_math(&mut self, bm: &parser::ast::Math) -> String {
        format!("$$\n{}\n$$", bm.content)
    }
    fn emit_inline_math(&mut self, bm: &str) -> String {
        format!("${}$", bm)
    }

    /// Standard Markdown image syntax: `![alt](src)`. The `caption` (if any)
    /// doubles as the alt text — Markdown's image syntax has no separate
    /// "caption" concept, so this is the closest fit without inventing an
    /// HTML-in-Markdown escape hatch. A resolved `label` gets the same
    /// `{#slug}` anchor treatment as headings, so `@refs` to a figure can
    /// still land somewhere in renderers that support kramdown-style IALs
    /// (GitHub/plain CommonMark will just ignore the trailing `{#...}` text).
    fn emit_image(&mut self, img: &parser::ast::Image) -> String {
        let alt = img.caption.as_deref().unwrap_or("");
        match &img.label {
            Some(label) => format!("![{}]({}) {{#{}}}\n\n", alt, img.src, label.0),
            None => format!("![{}]({})\n\n", alt, img.src),
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn render(source: &str) -> String {
        let doc = parser::parser::parse(source).expect("source should parse");
        let doc = parser::lower::lower_document(doc).expect("document should be lowered");
        let resolved: parser::registry::ResolvedDocument = parser::semantic::resolve(doc);
        let mut generator = MarkdownGen;
        generator.generate(&resolved)
    }

    #[test]
    fn heading_gets_anchor_from_label() {
        let out = render("#h1[Getting Started]");
        assert!(out.contains("# Getting Started {#getting-started}"));
    }

    #[test]
    fn explicit_label_used_in_anchor() {
        let out = render(r#"#h1(label: "good-chapter")[Really good title]"#);
        assert!(out.contains("{#good-chapter}"));
        assert!(!out.contains("{#really-good-title}"));
    }

    #[test]
    fn resolved_ref_becomes_markdown_link() {
        let out = render("See @intro\n\n#h1[Intro]");
        assert!(out.contains("[intro](#intro)"), "got: {out}");
    }

    #[test]
    fn dangling_ref_does_not_render_as_a_link() {
        let out = render("See @nowhere");
        assert!(!out.contains("[nowhere](#nowhere)"));
        assert!(out.contains("`@nowhere`"), "got: {out}");
    }

    #[test]
    fn bold_and_italic_unchanged() {
        let out = render("Hello *world* and _friend_");
        assert!(out.contains("**world**"));
        assert!(out.contains("_friend_"));
    }

    #[test]
    fn image_renders_as_markdown_image() {
        let out = render(r#"#figure_img(src: "test.jpg")"#);
        assert!(out.contains("![](test.jpg)"), "got: {out}");
    }

    #[test]
    fn image_caption_becomes_alt_text() {
        let out = render(r#"#figure_img(src: "test.jpg", caption: "a cat")"#);
        assert!(out.contains("![a cat](test.jpg)"), "got: {out}");
    }

    #[test]
    fn image_with_label_gets_anchor() {
        let out = render(r#"#figure_img(src: "test.jpg", label: cat-pic)"#);
        assert!(out.contains("{#cat-pic}"), "got: {out}");
    }

    #[test]
    fn proof_links_to_theorem() {
        let out = render("#theorem(label: pyth)[x]\n\n#proof(of: pyth)[y]");
        assert!(out.contains("**Proof of [pyth](#pyth).**"), "got: {out}");
    }
}
