use crate::ast;
use crate::lexer;

// ═════════════════════════════════════════════════════════════════════════════
// Parser
// ═════════════════════════════════════════════════════════════════════════════

pub struct Parser {
    tokens: Vec<lexer::Token>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<lexer::Token>) -> Self {
        Parser { tokens, pos: 0 }
    }

    // ── Cursor helpers ────────────────────────────────────────────────────────
    /// Reads the next character. Returns None if the lexer is at the end.
    fn peek(&self) -> Option<&lexer::Token> {
        self.tokens.get(self.pos)
    }

    /// Reads the next character. Returns None if the lexer is at the end.
    fn peek_forward(&self, count: usize) -> Option<&lexer::Token> {
        self.tokens.get(self.pos + count)
    }

    fn previous(&self) -> Option<&lexer::Token> {
        if self.pos == 0 {
            None
        } else {
            self.tokens.get(self.pos - 1)
        }
    }

    /// Returns the current token and moves the cursor forwards
    fn advance(&mut self) -> Option<&lexer::Token> {
        let t = self.tokens.get(self.pos);

        self.pos += 1;
        t
    }

    /// Consume the next token only if it matches the expected variant.
    /// Returns true if it matched and was consumed.
    fn eat(&mut self, expected: &lexer::Token) -> bool {
        if self.peek() == Some(expected) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn is_at_eof(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    /// Skip any leading newlines.
    fn skip_newlines(&mut self) {
        while self.peek() == Some(&lexer::Token::Newline) {
            self.advance();
        }
    }

    // ── Content block parsing ─────────────────────────────────────────────────
    // Parses a run of blocks until the content block is finished: either EOF,
    // or a `]` that closes an enclosing construct (e.g. a func-call body). The
    // `]` itself is left unconsumed so the caller (whoever opened it) decides
    // what to do with it — this function only knows how to stop, not how to
    // consume the closer.
    fn parse_content_block(&mut self) -> Result<Vec<ast::Block>, ast::ParseError> {
        let mut body = Vec::new();
        loop {
            self.skip_newlines();

            match self.peek() {
                None | Some(lexer::Token::RBracket) => break,
                _ => {}
            }

            // Push to the document. If an error occured add context
            let block = self.parse_block();

            body.push(block.map_err(|mut e| {
                // If the parsing errored, add context about the error
                if self.tokens.len() < self.pos {
                    eprintln!("Error occured {:?}", self.tokens[self.pos]);
                } else {
                    println!("Error occured at EOF");
                }

                // Count lines
                let mut line_number = 1;
                for token in &self.tokens[0..self.pos] {
                    line_number += token.get_newlines_count();
                }

                let context_string = format!(
                    "Token number: {}\n\
                    Approximate line number: {} \n\
                    Previous token: {} \n\
                    Current token: {} \n\
                    Next token: {}
                    ",
                    self.pos,
                    line_number,
                    match self.previous() {
                        Some(token) => token.clone().to_string(),
                        None => String::from("There is no previous token"),
                    },
                    match self.peek() {
                        Some(token) => token.clone().to_string(),
                        None => String::from("There is no current token"),
                    },
                    match self.peek_forward(1) {
                        Some(token) => token.clone().to_string(),
                        None => String::from("There is no next token"),
                    }
                );

                // Adding context
                e.message += &format!("\nAdditional context: \n{}", context_string);
                e.set_line_number(line_number.try_into().expect("usize exceeded u64 bounds"));
                e
            })?);

            // self.advance();
        }

        Ok(body)
    }

    // ── Top-level entry point ─────────────────────────────────────────────────

    fn parse_document(&mut self) -> Result<ast::Document, ast::ParseError> {
        // At the top level there's no enclosing `]`, so parse_content_block
        // will only ever stop at EOF — same behavior as before the split.
        let body = self.parse_content_block()?;
        Ok(ast::Document { body })
    }

    /// Indentation level at the cursor: the Indent(n) token's value if one is
    /// present, or 0 if the next token is a marker with no Indent in front of
    /// it. Doesn't consume anything.
    fn peek_indent(&self) -> usize {
        match self.peek() {
            Some(lexer::Token::Indent(n)) => *n,
            _ => 0,
        }
    }

    /// Returns the marker token (Dash/Plus) that starts the current line, if
    /// the line is a list item at the given indent level — skipping over an
    /// Indent token if one matches that level. Returns None if the line
    /// isn't a list item, or its actual indent doesn't match `indent`.
    fn peek_marker_at(&self, indent: usize) -> Option<&lexer::Token> {
        match self.peek() {
            Some(lexer::Token::Indent(n)) if *n == indent => match self.tokens.get(self.pos + 1) {
                Some(t @ lexer::Token::Dash) | Some(t @ lexer::Token::Plus) => Some(t),
                _ => None,
            },
            Some(t @ lexer::Token::Dash) | Some(t @ lexer::Token::Plus) if indent == 0 => Some(t),
            _ => None,
        }
    }

    /// Consumes a leading Indent token if it's present and matches the
    /// expected level; no-op (and no error) otherwise, since depth-0 items
    /// never have one to consume.
    fn eat_indent(&mut self, expected: usize) {
        if matches!(self.peek(), Some(lexer::Token::Indent(n)) if *n == expected) {
            self.advance();
        }
    }

    // ── Block parsing ─────────────────────────────────────────────────────────

    fn parse_block(&mut self) -> Result<ast::Block, ast::ParseError> {
        match self.peek() {
            // #funcname — could be a heading or a generic func call
            Some(lexer::Token::Hash) => {
                // peek ahead: Hash then Ident
                let name = match self.tokens.get(self.pos + 1) {
                    Some(lexer::Token::Ident(n)) => n.clone(),
                    _ => return Err(ast::ParseError::new("expected identifier after #")),
                };

                match name.as_str() {
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "heading" => self.parse_heading(),
                    _ => {
                        // Remember where the call started in case we need to backtrack.
                        let start = self.pos;
                        let fc = self.parse_func_call()?;

                        match self.peek() {
                            // Alone on its line, at EOF, or directly followed by the `]` that
                            // closes the enclosing content block → keep it as a block.
                            None | Some(lexer::Token::Newline) | Some(lexer::Token::RBracket) => {
                                Ok(ast::Block::FuncCall(fc))
                            }
                            _ => {
                                self.pos = start;
                                self.parse_paragraph()
                            }
                        }
                    }
                }
            }

            Some(lexer::Token::Dash) | Some(lexer::Token::Plus) => self.parse_list(),

            Some(lexer::Token::Math(math)) if math.is_block => {
                let math_content = math.clone();
                self.advance();
                Ok(ast::Block::BlockMath(math_content))
            }

            Some(lexer::Token::CodeBlock(_)) => {
                if let Some(lexer::Token::CodeBlock(cb)) = self.advance() {
                    Ok(ast::Block::CodeBlock(cb.clone()))
                } else {
                    unreachable!()
                }
            }

            Some(lexer::Token::Indent(_)) => self.parse_list(),

            // Anything else starts a paragraph
            _ => self.parse_paragraph(),
        }
    }

    // ── List item ─────────────────────────────────────────────────────────────
    // Inline content of a single list item: from right after the consumed
    // marker until end-of-line, EOF, the start of the next item (sibling or
    // nested), or a block-level #. One item = one line, no blank-line
    // continuation the way ordinary paragraphs allow.

    fn parse_list_item_inlines(&mut self) -> Result<Vec<ast::Inline>, ast::ParseError> {
        let mut inlines = Vec::new();

        loop {
            match self.peek() {
                // End of line / EOF → item done. Newline left unconsumed so
                // the caller can use it before deciding what comes next.
                None | Some(lexer::Token::Newline) => break,

                // Indent / Dash / Plus start a new item — don't consume,
                // let parse_list decide whether it's a sibling or nested.
                Some(lexer::Token::Indent(_))
                | Some(lexer::Token::Dash)
                | Some(lexer::Token::Plus) => break,

                // Block-level # ends the item, same as parse_paragraph.
                Some(lexer::Token::Hash) => break,

                _ => inlines.push(self.parse_inline()?),
            }
        }

        Ok(inlines)
    }

    // ── List ──────────────────────────────────────────────────────────────────
    // Lists are one item per line with a leading marker:
    //   - unordered item
    //   + ordered item
    // Nesting is expressed via leading spaces. The lexer surfaces those as a
    // separate Indent(n) token immediately before the marker — but only when
    // n > 0; a depth-0 marker has no Indent token in front of it at all, so
    // "no Indent token" and "Indent(0)" both mean indent level 0.
    //
    // `own_indent` is the indentation level shared by every item in *this*
    // call's list. It's fixed by the first item this call sees. A sibling
    // line at exactly that indent continues the list; a deeper indent starts
    // a nested list owned by the previous item (parsed via a recursive call);
    // anything shallower, a different marker, or a non-list token ends this
    // list and is left unconsumed for the caller.

    fn parse_list(&mut self) -> Result<ast::Block, ast::ParseError> {
        let own_indent = self.peek_indent();
        let marker = self
            .peek_marker_at(own_indent)
            .cloned()
            .ok_or_else(|| ast::ParseError::new("parse_list called without a list marker"))?;
        let ordered = matches!(marker, lexer::Token::Plus);

        let mut items: Vec<Vec<ast::Block>> = Vec::new();

        loop {
            let line_indent = self.peek_indent();

            // Does this line belong to *this* list (same indent, same marker)?
            let is_sibling =
                line_indent == own_indent && self.peek_marker_at(line_indent) == Some(&marker);

            if !is_sibling {
                break;
            }

            self.eat_indent(own_indent);
            self.advance(); // consume the marker (Dash/Plus)
            let inlines = self.parse_list_item_inlines()?;
            let mut item_blocks: Vec<ast::Block> = vec![ast::Block::from(inlines)];
            self.eat(&lexer::Token::Newline);

            // A more deeply indented list line right after this item belongs
            // to it as a nested list — recurse and fold the result in.
            let next_indent = self.peek_indent();
            if next_indent > own_indent && self.peek_marker_at(next_indent).is_some() {
                let nested = self.parse_list()?;
                item_blocks.push(nested);
            }

            items.push(item_blocks);
        }

        Ok(ast::Block::List(ast::List { ordered, items }))
    }

    // ── Heading ───────────────────────────────────────────────────────────────

    fn parse_heading(&mut self) -> Result<ast::Block, ast::ParseError> {
        self.advance(); // consume Hash
        let name = match self.advance() {
            Some(lexer::Token::Ident(n)) => n.clone(),
            _ => return Err(ast::ParseError::new("expected heading name")),
        };

        let level = match name.as_str() {
            "h1" | "heading" => 1,
            "h2" => 2,
            "h3" => 3,
            "h4" => 4,
            "h5" => 5,
            "h6" => 6,
            _ => 1,
        };

        let args = if matches!(self.peek(), Some(lexer::Token::LParen)) {
            let parsed = self.parse_args()?;
            parsed
        } else {
            Vec::new()
        };

        let label = args.iter().find_map(|arg| match arg {
            ast::Arg::Named { key, value } if key == "label" => Some(value),
            _ => None,
        });

        // expect [
        if !self.eat(&lexer::Token::LBracket) {
            return Err(ast::ParseError::new(format!(
                "expected '[' after #{:?}",
                name
            )));
        }

        let body = self.parse_inlines()?; // reads until ]

        // Auto-slag a label if a label was not provided
        let label: Option<ast::NodeId> = match label {
            Some(ast::Value::Str(string)) => {
                let id = ast::NodeId::from_str(string).map_err(|_| {
                    ast::ParseError::new(format!(
                        "label argument must be ascii alphanumeric, not {string}"
                    ))
                })?;
                Some(id)
            }
            Some(ast::Value::Ident(id)) => Some(id.clone()),
            Some(_) => {
                return Err(ast::ParseError::new(
                    "The heading must have a string as a label".to_string(),
                ));
            }
            None => match &body[0] {
                ast::Inline::Text(s) => Some(ast::NodeId::slugify(s)),
                _ => None,
            },
        };

        Ok(ast::Block::Heading(ast::Heading {
            level,
            body,
            id: None,
            label,
        }))
    }

    // ── Paragraph ────────────────────────────────────────────────────────────
    // A paragraph runs until a blank line (two consecutive newlines) or EOF.

    fn parse_paragraph(&mut self) -> Result<ast::Block, ast::ParseError> {
        let mut inlines = Vec::new();

        loop {
            match self.peek() {
                // blank line or end of file → paragraph is done
                None | Some(lexer::Token::Newline) => {
                    self.eat(&lexer::Token::Newline);
                    break;
                }

                Some(lexer::Token::CodeBlock(_)) | Some(lexer::Token::RBracket) => break, // Stop paragraph on ]

                _ => {
                    inlines.push(self.parse_inline()?);
                }
            }
        }

        Ok(ast::Block::Paragraph(inlines))
    }

    // ── Inline list ───────────────────────────────────────────────────────────
    /// Parses inline content until `]` or EOF (used inside [...] bodies).
    fn parse_inlines(&mut self) -> Result<Vec<ast::Inline>, ast::ParseError> {
        let mut inlines = Vec::new();

        loop {
            match self.peek() {
                None | Some(lexer::Token::RBracket) => {
                    self.eat(&lexer::Token::RBracket); // consume the closing ]
                    break;
                }
                Some(lexer::Token::Newline) => {
                    self.advance();
                    // a newline inside [...] becomes a space
                    inlines.push(ast::Inline::Text(" ".into()));
                }

                Some(lexer::Token::Plus) => {
                    self.advance();
                    inlines.push(ast::Inline::Text("+".to_string()));
                }

                Some(lexer::Token::Dash) => {
                    self.advance();
                    inlines.push(ast::Inline::Text("-".to_string()));
                }

                // Some(lexer::Token::Colon) => { self.advance(); inlines.push(ast::Inline::Text(":".to_string())) }
                // Some(lexer::Token::Comma) => { self.advance(); inlines.push(ast::Inline::Text(",".to_string())) }
                _ => inlines.push(self.parse_inline()?),
            }
        }

        Ok(inlines)
    }

    // ── Single inline node ────────────────────────────────────────────────────

    fn parse_inline(&mut self) -> Result<ast::Inline, ast::ParseError> {
        match self.peek() {
            Some(lexer::Token::Text(_)) => {
                if let Some(lexer::Token::Text(s)) = self.advance() {
                    Ok(ast::Inline::Text(s.clone()))
                } else {
                    unreachable!()
                }
            }

            // *bold content*
            Some(lexer::Token::Star) => {
                self.advance(); // consume opening *
                let inner = self.parse_until_token(&lexer::Token::Star)?;
                self.eat(&lexer::Token::Star); // consume closing *
                Ok(ast::Inline::Bold(inner))
            }

            // _italic content_
            Some(lexer::Token::Underscore) => {
                self.advance(); // consume opening _
                let inner = self.parse_until_token(&lexer::Token::Underscore)?;
                self.eat(&lexer::Token::Underscore); // consume closing _
                Ok(ast::Inline::Italic(inner))
            }

            // @reference
            Some(lexer::Token::At(_)) => {
                if let Some(lexer::Token::At(label)) = self.advance() {
                    let label_as_node = match ast::NodeId::from_str(label) {
                        Ok(id) => id,
                        Err(e) => return Err(ast::ParseError::new(e)),
                    };

                    let reference = ast::Ref {
                        label: label_as_node,
                        resolved: None,
                    };
                    Ok(ast::Inline::Ref(reference))
                } else {
                    unreachable!()
                }
            }

            // #funcname — inline function call
            Some(lexer::Token::Hash) => {
                let fc = self.parse_func_call()?;
                Ok(ast::Inline::FuncCall(fc))
            }

            Some(lexer::Token::Colon) => {
                self.advance();
                Ok(ast::Inline::Text(":".to_string()))
            }

            Some(lexer::Token::Comma) => {
                self.advance();
                Ok(ast::Inline::Text(",".to_string()))
            }

            Some(lexer::Token::LParen) => {
                self.advance();
                Ok(ast::Inline::Text("(".to_string()))
            }

            Some(lexer::Token::RParen) => {
                self.advance();
                Ok(ast::Inline::Text(")".to_string()))
            }

            Some(lexer::Token::RBracket) => {
                self.advance();
                Ok(ast::Inline::Text("]".to_string()))
            }

            Some(lexer::Token::LBracket) => {
                self.advance();
                Ok(ast::Inline::Text("[".to_string()))
            }

            Some(lexer::Token::Math(math)) => {
                // Clone the content immediately so we don't hold a reference to `self`
                let content = math.content.clone();

                // Make sure that block level math is not inline
                if math.is_block {
                    return Err(ast::ParseError::new(format!(
                        "unexpected block level math in inline position {}",
                        content
                    )));
                }

                self.advance(); // This is now safe to call!
                Ok(ast::Inline::InlineMath(content))
            }

            Some(lexer::Token::InlineCode(_)) => {
                if let Some(lexer::Token::InlineCode(s)) = self.advance() {
                    Ok(ast::Inline::Code(s.clone()))
                } else {
                    unreachable!()
                }
            }

            other => Err(ast::ParseError::new(format!(
                "unexpected token ({}) in inline position: {:?}",
                self.debug_current_position(),
                other
            ))),
        }
    }

    // ── Parse inlines until a specific closing token ──────────────────────────
    // Used for *bold* and _italic_ so we don't have to duplicate logic.

    fn parse_until_token(
        &mut self,
        close: &lexer::Token,
    ) -> Result<Vec<ast::Inline>, ast::ParseError> {
        let mut inlines = Vec::new();

        loop {
            match self.peek() {
                None => break,
                t if t == Some(close) => break,
                Some(lexer::Token::Newline) => {
                    self.advance();
                    inlines.push(ast::Inline::Text(" ".into()));
                }
                _ => inlines.push(self.parse_inline()?),
            }
        }

        Ok(inlines)
    }

    // ── Function call: #name(key: val)[body] ──────────────────────────────────
    // Both the arg list (...) and the body [...] are optional.

    fn parse_func_call(&mut self) -> Result<ast::FuncCall, ast::ParseError> {
        self.advance(); // consume Hash

        let name = match self.advance() {
            Some(lexer::Token::Ident(n)) => n.clone(),
            _ => return Err(ast::ParseError::new("expected function name after #")),
        };

        // optional named args: (key: value, key: value)
        let args = if self.peek() == Some(&lexer::Token::LParen) {
            self.parse_args()?
        } else {
            vec![]
        };

        // optional body: [block content]
        let bodies = self.parse_multiple_bodies()?;

        /*
        let body = if self.peek() == Some(&lexer::Token::LBracket) {
            self.advance(); // consume [
                Some(self.parse_inlines()?)
            } else {
                None
        };

        */

        Ok(ast::FuncCall {
            name,
            args,
            bodies,
            id: None,
        })
    }

    fn parse_multiple_bodies(&mut self) -> Result<Option<Vec<Vec<ast::Block>>>, ast::ParseError> {
        let mut bodies: Vec<Vec<ast::Block>> = Vec::new();

        while self.peek() == Some(&lexer::Token::LBracket) {
            self.advance(); // consume [
            let body = self.parse_content_block()?; // stops at ] or EOF, doesn't consume it
            // if not at EOF or ], throw error
            if !self.is_at_eof() && !self.eat(&lexer::Token::RBracket) {
                return Err(ast::ParseError::new(format!(
                    "expected ']' to close content block"
                )));
            }
            bodies.push(body);
        }

        Ok(if bodies.is_empty() {
            None
        } else {
            Some(bodies)
        })
    }

    // ── Arg list: (value, key: value, ...) ────────────────────────────────────
    /// Supports both positional args (bare value, no key) and named args
    /// (key: value). Distinguishing the two requires one token of lookahead:
    /// after reading a candidate value token, check whether a `:` follows —
    /// if so, that token was actually the *key*, not a positional value, and
    /// we back up and re-parse it as `key: value`.
    ///
    /// Still string-only for values — no ints/floats/bools/content yet.
    fn parse_args(&mut self) -> Result<Vec<ast::Arg>, ast::ParseError> {
        self.advance(); // consume (
        let mut args: Vec<ast::Arg> = Vec::new();

        loop {
            // skip whitespace tokens
            while self.eat(&lexer::Token::Newline) {}

            if self.eat(&lexer::Token::RParen) {
                break;
            }

            // Peek two tokens ahead to decide named vs. positional:
            // Ident/Str followed by Colon => named; anything else => positional.
            let is_named = matches!(
                self.peek(),
                Some(lexer::Token::Ident(_)) | Some(lexer::Token::Str(_))
            ) && self.tokens.get(self.pos + 1) == Some(&lexer::Token::Colon);

            if is_named {
                // key
                let key = match self.advance() {
                    Some(lexer::Token::Ident(k)) => k.0.clone(),
                    Some(lexer::Token::Str(k)) => k.clone(),
                    other => {
                        return Err(ast::ParseError::new(format!(
                            "expected argument key, got {:?}",
                            other
                        )));
                    }
                };

                // :
                if !self.eat(&lexer::Token::Colon) {
                    return Err(ast::ParseError::new(format!(
                        "expected ':' after argument key '{}'",
                        key
                    )));
                }

                // value (string literal, number or bareword identifier)
                let value = match self.advance() {
                    Some(lexer::Token::Str(v)) => ast::Value::Str(v.clone()),
                    Some(lexer::Token::Ident(v)) => match v.0.as_str() {
                        "true" => ast::Value::Bool(true),
                        "false" => ast::Value::Bool(false),
                        _ => ast::Value::Ident(v.clone()),
                    },
                    Some(lexer::Token::Number(f)) => {
                        if f.fract() == 0.0 {
                            // It has no decimal part -> convert to AST Int
                            ast::Value::Int(*f as i64)
                        } else {
                            // It has a decimal part -> keep as AST Float
                            ast::Value::Float(*f)
                        }
                    }
                    other => {
                        return Err(ast::ParseError::new(format!(
                            "expected argument value, got {:?}",
                            other
                        )));
                    }
                };

                args.push(ast::Arg::Named { key, value });
            } else {
                // positional: just a bare value, no key/colon
                let value = match self.advance() {
                    Some(lexer::Token::Str(v)) => v.clone(),
                    Some(lexer::Token::Ident(v)) => v.0.clone(),
                    other => {
                        return Err(ast::ParseError::new(format!(
                            "expected argument value, got {:?}",
                            other
                        )));
                    }
                };

                args.push(ast::Arg::Positional(ast::Value::Str(value)));
            }

            // optional comma between args
            self.eat(&lexer::Token::Comma);
        }

        Ok(args)
    }

    // DEBUG
    fn debug_current_position(&self) -> String {
        format!(
            "Current: T{} {:?}",
            self.pos,
            self.peek()
                .unwrap_or(&lexer::Token::Text("THERE WAS NO TOKEN!".to_string()))
        )
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Public entry point
// ═════════════════════════════════════════════════════════════════════════════

pub fn parse(input: &str) -> Result<ast::Document, ast::ParseError> {
    let tokens = match lexer::tokenize(input) {
        Ok(result) => result,
        Err(e) => return Err(e),
    };
    let mut parser = Parser::new(tokens);
    parser.parse_document()
}

// ═════════════════════════════════════════════════════════════════════════════
// Main — demo
// ═════════════════════════════════════════════════════════════════════════════

pub fn main() {
    let source = r#"
#h1[Getting Started]
This is a paragraph with *bold* and _italic_ text.
See also @introduction and @setup.

#h2[Installation]
Run #code[cargo build] to compile.

#note(type: warning)[This is *important*]
"#;

    println!("━━━ Source ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!("{}", source.trim());
    println!("\n━━━ AST ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");

    match parse(source) {
        Ok(doc) => println!("{:#?}", doc),
        Err(e) => eprintln!("Parse error: {}", e.message),
    }
}

#[cfg(debug_assertions)]
pub fn print_blocks(blocks: &Vec<ast::Block>) {
    for block in blocks {
        println!("  {:?}", block);
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Tests
// ═════════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_heading() {
        let doc = parse("#h1[Hello world]").unwrap();
        assert_eq!(doc.body.len(), 1);
        match &doc.body[0] {
            ast::Block::Heading(h) => {
                assert_eq!(h.level, 1);
                assert!(matches!(&h.body[0], ast::Inline::Text(t) if t == "Hello world"));
            }
            _ => panic!("expected heading"),
        }
    }

    #[test]
    fn test_bold_inline() {
        let doc = parse("Hello *world*").unwrap();
        match &doc.body[0] {
            ast::Block::Paragraph(inlines) => {
                assert!(matches!(&inlines[0], ast::Inline::Text(t) if t == "Hello "));
                assert!(matches!(&inlines[1], ast::Inline::Bold(_)));
            }
            _ => panic!("expected paragraph"),
        }
    }

    #[test]
    fn test_reference() {
        let doc = parse("See @intro").unwrap();
        match &doc.body[0] {
            ast::Block::Paragraph(inlines) => {
                assert!(matches!(&inlines[1], ast::Inline::Ref(l) if l.label.0 == "intro"));
            }
            _ => panic!("expected paragraph"),
        }
    }

    #[test]
    fn test_func_call_with_args_multiple_types() {
        let doc =
            parse(r#"#note(aString: "warning", aFloat: 3.1415, aInteger: 7)[Read this]"#).unwrap();

        #[cfg(debug_assertions)]
        {
            print_blocks(&doc.body);
        }

        match &doc.body[0] {
            ast::Block::FuncCall(fc) => {
                assert_eq!(fc.name.0, "note");

                if let ast::Arg::Named {
                    key,
                    value: ast::Value::Str(val_str),
                } = &fc.args[0]
                {
                    assert_eq!(key, "aString");
                    assert_eq!(val_str, "warning");
                } else if let ast::Arg::Named {
                    key,
                    value: ast::Value::Float(val_float),
                } = &fc.args[1]
                {
                    assert_eq!(key, "aFloat");
                    assert_eq!(*val_float, 3.1415); // error: can't compare `&f64` with `{float}`
                } else if let ast::Arg::Named {
                    key,
                    value: ast::Value::Int(val_int),
                } = &fc.args[2]
                {
                    assert_eq!(key, "aInteger");
                    assert_eq!(*val_int, 7); // can't compare `&i64` with `{integer}`
                } else {
                    panic!("Expected a Named argument containing a Value::String");
                }

                assert!(fc.bodies.is_some());
            }

            _ => panic!("expected func call"),
        }
    }

    #[test]
    fn test_func_call_with_args_simple() {
        let doc = parse(r#"#note(type: "warning")[Read this]"#).unwrap();

        #[cfg(debug_assertions)]
        {
            print_blocks(&doc.body);
        }

        match &doc.body[0] {
            ast::Block::FuncCall(fc) => {
                assert_eq!(fc.name.0, "note");

                if let ast::Arg::Named {
                    key,
                    value: ast::Value::Str(val_str),
                } = &fc.args[0]
                {
                    assert_eq!(key, "type");
                    assert_eq!(val_str, "warning");
                } else {
                    panic!("Expected a Named argument containing a Value::String");
                }

                assert!(fc.bodies.is_some());
            }

            _ => panic!("expected func call"),
        }
    }

    #[test]
    fn test_multiple_blocks() {
        let doc = parse("#h1[Title]\nSome text\n#h2[Section]").unwrap();
        assert_eq!(doc.body.len(), 3);
    }

    #[test]
    fn code_block_round_trips() {
        let doc = parse("```rust\nlet x = 1;\n```").unwrap();
        match &doc.body[0] {
            ast::Block::CodeBlock(cb) => {
                assert_eq!(cb.language.as_deref(), Some("rust"));
                assert_eq!(cb.content, "let x = 1;");
            }
            _ => panic!("expected code block"),
        }
    }

    #[test]
    fn test_positional_arg_only() {
        let doc = parse(r#"#fig("a cat")[meow]"#).unwrap();
        match &doc.body[0] {
            ast::Block::FuncCall(fc) => {
                assert_eq!(fc.name.0, "fig");
                assert_eq!(fc.args.len(), 1);
                match &fc.args[0] {
                    ast::Arg::Positional(ast::Value::Str(v)) => assert_eq!(v, "a cat"),
                    other => panic!("expected positional Str arg, got {:?}", other),
                }
            }
            _ => panic!("expected func call"),
        }
    }

    #[test]
    fn test_named_arg_only() {
        let doc = parse(r#"#fig(label: "cat-pic")[meow]"#).unwrap();
        match &doc.body[0] {
            ast::Block::FuncCall(fc) => {
                assert_eq!(fc.args.len(), 1);
                match &fc.args[0] {
                    ast::Arg::Named {
                        key,
                        value: ast::Value::Str(v),
                    } => {
                        assert_eq!(key, "label");
                        assert_eq!(v, "cat-pic");
                    }
                    other => panic!("expected named Str arg, got {:?}", other),
                }
            }
            _ => panic!("expected func call"),
        }
    }

    #[test]
    fn test_mixed_positional_and_named_args() {
        let doc = parse(r#"#fig("a cat", label: "cat-pic")[meow]"#).unwrap();
        match &doc.body[0] {
            ast::Block::FuncCall(fc) => {
                assert_eq!(fc.args.len(), 2);

                match &fc.args[0] {
                    ast::Arg::Positional(ast::Value::Str(v)) => assert_eq!(v, "a cat"),
                    other => panic!("expected positional Str arg, got {:?}", other),
                }

                match &fc.args[1] {
                    ast::Arg::Named {
                        key,
                        value: ast::Value::Str(v),
                    } => {
                        assert_eq!(key, "label");
                        assert_eq!(v, "cat-pic");
                    }
                    other => panic!("expected named Str arg, got {:?}", other),
                }
            }
            _ => panic!("expected func call"),
        }
    }

    #[test]
    fn test_multiple_named_args() {
        let doc = parse(r#"#figure(caption: "a cat", label: "cat-pic")[meow]"#).unwrap();
        match &doc.body[0] {
            ast::Block::FuncCall(fc) => {
                assert_eq!(fc.args.len(), 2);

                match &fc.args[0] {
                    ast::Arg::Named {
                        key,
                        value: ast::Value::Str(v),
                    } => {
                        assert_eq!(key, "caption");
                        assert_eq!(v, "a cat");
                    }
                    other => panic!("expected named Str arg, got {:?}", other),
                }

                match &fc.args[1] {
                    ast::Arg::Named {
                        key,
                        value: ast::Value::Str(v),
                    } => {
                        assert_eq!(key, "label");
                        assert_eq!(v, "cat-pic");
                    }
                    other => panic!("expected named Str arg, got {:?}", other),
                }
            }
            _ => panic!("expected func call"),
        }
    }

    #[test]
    fn test_named_arg_value_with_hyphen_is_not_split() {
        // Regression test: values inside "..." previously got split into two
        // Text tokens at the hyphen, because read_text() stopped at '-'
        // unconditionally. This must now come through as a single Str token.
        let doc = parse(r#"#figure(caption: "a cat", label: "cat-pic")[meow]"#).unwrap();
        match &doc.body[0] {
            ast::Block::FuncCall(fc) => {
                match &fc.args[1] {
                    ast::Arg::Named {
                        key,
                        value: ast::Value::Str(v),
                    } => {
                        assert_eq!(key, "label");
                        assert_eq!(v, "cat-pic"); // not "cat" + lost dash + "pic"
                    }
                    other => panic!("expected named Str arg, got {:?}", other),
                }
            }
            _ => panic!("expected func call"),
        }
    }

    #[test]
    fn test_bareword_ident_value_still_supported() {
        // Barewords (no quotes) should still work for both positional and
        // named args, since Token::Ident is accepted alongside Token::Str.
        let doc = parse(r#"#note(type: warning)[heads up]"#).unwrap();
        match &doc.body[0] {
            ast::Block::FuncCall(fc) => match &fc.args[0] {
                ast::Arg::Named {
                    key,
                    value: ast::Value::Ident(v),
                } => {
                    assert_eq!(key, "type");
                    assert_eq!(v.0, "warning");
                }
                other => panic!("expected named Str arg, got {:?}", other),
            },
            _ => panic!("expected func call"),
        }
    }

    #[test]
    fn test_multiline_blocks_in_func_calls() {
        let doc = parse("#note[\nheads up\n]").unwrap();
        match &doc.body[0] {
            ast::Block::FuncCall(_fc) => {
                /*match &fc.body {
                    ast::Arg::Named { key, value: ast::Value::Ident(v) } => {
                        assert_eq!(key, "type");
                        assert_eq!(v.0, "warning");
                    }
                    other => panic!("expected named Str arg, got {:?}", other),
                }*/
            }
            _ => panic!("expected func call"),
        }
    }

    #[test]
    fn test_test() {
        let doc = parse(r#"This is-a test"#).unwrap();
        assert_eq!(
            doc.body,
            vec![ast::Block::Paragraph(vec![ast::Inline::Text(
                "This is-a test".to_string()
            )])]
        );
    }

    #[test]
    fn test_parenthetical_prose_is_unaffected() {
        // A '(' not preceded by #Hash Ident should never enter function-call
        // arg tokenization, so quotes inside ordinary parens stay inert text.
        let doc = parse(r#"The cat (she calls him "Mittens") sleeps all day."#).unwrap();
        match &doc.body[0] {
            ast::Block::Paragraph(_) => { /* just needs to parse without error */ }
            other => panic!("expected paragraph, got {:?}", other),
        }
    }
}
