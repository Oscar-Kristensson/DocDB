
pub trait CodeGen {
    // Entry point
    fn generate(&mut self, doc: &parser::registry::ResolvedDocument) -> String {
        let mut out = String::new();
        for block in &doc.body {
            out.push_str(&self.emit_block(block));
        }
        out
    }

    // Blocks
    fn emit_block(&mut self, block: &parser::ast::Block) -> String {
        match block {
            parser::ast::Block::Heading(h)           => self.emit_heading(h),
            parser::ast::Block::Paragraph(ins)   => self.emit_paragraph(ins),
            parser::ast::Block::CodeBlock(cb)      => self.emit_code_block(cb),
            parser::ast::Block::Theorem(_)                     => "TBD".to_string(),
            parser::ast::Block::Definition(_)                  => "TBD".to_string(),
            parser::ast::Block::Note(_)                  => "TBD".to_string(),
            parser::ast::Block::List(l)                 => self.emit_list(l),
            parser::ast::Block::Table(t)               => self.emit_table(t),
            parser::ast::Block::FuncCall(fc)        => self.emit_func_call_block(fc),
            parser::ast::Block::BlockMath(bm)           => self.emit_block_math(bm),
            parser::ast::Block::Image(_img)            => "TBD".to_string(),
        }
    }

    // Inlines
    fn emit_inline(&mut self, inline: &parser::ast::Inline) -> String {
        match inline {
            parser::ast::Inline::Text(s)            => self.emit_text(s),
            parser::ast::Inline::Bold(ins)     => self.emit_bold(ins),
            parser::ast::Inline::Italic(ins)   => self.emit_italic(ins),
            parser::ast::Inline::Code(s)            => self.emit_inline_code(s),
            parser::ast::Inline::Ref(r)                => self.emit_ref(r),
            parser::ast::Inline::FuncCall(fc)     => self.emit_func_call_inline(fc),
            parser::ast::Inline::InlineMath(im)     => self.emit_inline_math(im),
            _ => String::from("Implement this type!"),
        }
    }

    // -- Primitives each target must implement --
    fn emit_heading(&mut self, h: &parser::ast::Heading) -> String;
    fn emit_paragraph(&mut self, inlines: &[parser::ast::Inline]) -> String;
    fn emit_code_block(&mut self, cb: &parser::ast::CodeBlock) -> String;
    fn emit_list(&mut self, list: &parser::ast::List) -> String;
    fn emit_table(&mut self, list: &parser::ast::Table) -> String;
    fn emit_block_math(&mut self, list: &parser::ast::Math) -> String;
    fn emit_text(&mut self, s: &str) -> String;
    fn emit_bold(&mut self, inlines: &[parser::ast::Inline]) -> String;
    fn emit_italic(&mut self, inlines: &[parser::ast::Inline]) -> String;
    fn emit_inline_code(&mut self, s: &str) -> String;
    fn emit_inline_math(&mut self, s: &str) -> String;
    fn emit_ref(&mut self, r: &parser::ast::Ref) -> String;

    // -- Optional: targets override only what they support --
    fn emit_func_call_block(&mut self, _: &parser::ast::FuncCall) -> String {
        String::new() // silently skip unknown calls by default
    }
    fn emit_func_call_inline(&mut self, _: &parser::ast::FuncCall) -> String {
        String::new()
    }

    fn emit_inlines(&mut self, inlines: &[parser::ast::Inline]) -> String {
        inlines.iter().map(|i| self.emit_inline(i)).collect()
    }
}