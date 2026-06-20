use crate::cgen;
pub struct MarkdownGen;

impl cgen::CodeGen for MarkdownGen {
    fn emit_heading(&mut self, h: &parser::ast::Heading) -> String {
        let prefix = "#".repeat(h.level as usize);
        let body = self.emit_inlines(&h.body);
        format!("{} {}\n\n", prefix, body)
    }

    fn emit_paragraph(&mut self, inlines: &[parser::ast::Inline]) -> String {
        format!("{}\n\n", self.emit_inlines(inlines))
    }

    fn emit_code_block(&mut self, cb: &parser::ast::CodeBlock) -> String {
        let lang = cb.language.as_deref().unwrap_or("");
        format!("```{}\n{}\n```\n\n", lang, cb.content)
    }

    fn emit_list(&mut self, list: &parser::ast::List) -> String {
        list.items.iter().enumerate().map(|(i, item)| {
            let content = item.iter().map(|b| self.emit_block(b)).collect::<String>();
            if list.ordered { format!("{}. {}", i + 1, content) }
            else             { format!("- {}", content) }
        }).collect()
    }

    fn emit_text(&mut self, s: &str) -> String { s.to_string() }
    fn emit_bold(&mut self, ins: &[parser::ast::Inline]) -> String {
        format!("**{}**", self.emit_inlines(ins))
    }
    fn emit_italic(&mut self, ins: &[parser::ast::Inline]) -> String {
        format!("_{}_", self.emit_inlines(ins))
    }
    fn emit_inline_code(&mut self, s: &str) -> String { format!("`{}`", s) }
    fn emit_ref(&mut self, r: &parser::ast::Ref) -> String { format!("[{}](#{})", r.label, r.label) }
    fn emit_block_math(&mut self, bm: &parser::ast::Math) -> String {
        format!("$$\n{}\n$$", bm.content)
    }
    fn emit_inline_math(&mut self, bm: &str) -> String {
        format!("${}$", bm)
    }

}