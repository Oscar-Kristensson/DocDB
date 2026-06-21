use crate::lexer;
use crate::ast;



// ═════════════════════════════════════════════════════════════════════════════
// Parser
// ═════════════════════════════════════════════════════════════════════════════


pub struct Parser {
    tokens: Vec<lexer::Token>,
    pos:    usize,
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

    /// Skip any leading newlines.
    fn skip_newlines(&mut self) {
        while self.peek() == Some(&lexer::Token::Newline) {
            self.advance();
        }
    }

    // ── Top-level entry point ─────────────────────────────────────────────────

    fn parse_document(&mut self) -> Result<ast::Document, ast::ParseError> {
        let mut body = Vec::new();
        loop {
            
            self.skip_newlines();
            if self.peek().is_none() { break; }

            // Push to the document. If an error occured add context
            let block = self.parse_block();



            body.push(block.map_err(|mut e| {
                // If the parsing errored, add context about the error
                eprintln!("Error occured {:?}", self.tokens[self.pos]);
                
                // Count lines
                let mut line_number = 1;
                for i in 0..self.pos {
                    if self.tokens[i] == lexer::Token::Newline { line_number += 1; }
                }

                let context_string = format!("Token number: {}\n\
                    Approximate line number: {} \n\
                    Previous token: {} \n\
                    Current token: {} \n\
                    ", 
                    self.pos, 
                    line_number, 
                    match self.previous() {
                        Some(token) => token.clone().to_string(), 
                        None => String::from("There is no previous token"), 
                    },
                    match self.peek() {
                        Some(token) => token.clone().to_string(), 
                        None => String::from("There is no next token"), 
                    },
                );



                // Adding context
                e.message += &format!("\nAdditional context: \n{}", context_string);
                e.set_line_number(line_number);
                e
            })?);

            // self.advance();
        }

        Ok(ast::Document { body })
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

                // Determin wether it is a header or a function
                match name.as_str() {
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "heading" => {
                        self.parse_heading()
                    }
                    _ => {
                        let fc = self.parse_func_call()?;
                        Ok(ast::Block::FuncCall(fc))
                    }
                }
            }

            Some(lexer::Token::Math(math)) if math.is_block() => {
                let math_content = math.clone();
                self.advance();
                Ok(ast::Block::BlockMath(math_content))
            }


            // Anything else starts a paragraph
            _ => {
                self.parse_paragraph()
            }
        }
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
            println!("Args! {}", self.debug_current_position());
            let parsed = self.parse_args()?;
            println!("Args: {:?}", parsed);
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
            return Err(ast::ParseError::new(format!("expected '[' after #{}", name)));
        }

        let body = self.parse_inlines()?; // reads until ]

        // Auto-slag a label if a label was not provided
        let label = match label {
            Some(value) => match value {
                ast::Value::Str(string) => Some(string.clone()),
                _ => return Err(ast::ParseError::new(format!("The heading must have a string as a label")))
            },
            None => None
        };


        Ok(ast::Block::Heading(ast::Heading { level, body, id: None, label }))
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
                // a block-level # at the start of a new line ends the paragraph
                Some(lexer::Token::Hash) => { 
                    break
                }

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
                    let reference = ast::Ref {
                        label: label.clone(),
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
                if math.is_block() {
                    return Err(
                        ast::ParseError::new(format!("unexpected block level math in inline position {}", content))
                    );
                }
                
                self.advance(); // This is now safe to call!
                Ok(ast::Inline::InlineMath(content))
            },

            other => Err(ast::ParseError::new(format!(
                "unexpected token ({}) in inline position: {:?}", self.debug_current_position(), other
            ))),
        }
    }

    // ── Parse inlines until a specific closing token ──────────────────────────
    // Used for *bold* and _italic_ so we don't have to duplicate logic.

    fn parse_until_token(&mut self, close: &lexer::Token) -> Result<Vec<ast::Inline>, ast::ParseError> {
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

        
        
        // optional body: [inline content]
        let body = self.parse_multiple_blocks();
        /*
        let body = if self.peek() == Some(&lexer::Token::LBracket) {
            self.advance(); // consume [
                Some(self.parse_inlines()?)
            } else {
                None
        };
            
        */

        Ok(ast::FuncCall { name, args, body, id: None })
    }


    fn parse_multiple_blocks(&mut self) -> Option<Vec<ast::Block>> {
        let mut paragraphs: Vec<ast::Block> = Vec::new();
        loop {
            // let inlines: Option<Vec<ast::Inline>> = 

            match self.peek() {
                Some(lexer::Token::LBracket) => {
                    self.advance(); // consume [
                    match self.parse_inlines() {
                        Ok(inlines_vec) => {
                            // `inlines_vec` is your Vec<ast::Inline>
                            let para = ast::Block::from(inlines_vec);
                            paragraphs.push(para);
                        }
                        Err(e) => {
                            // Handle the error here (e.g., log it, panic, or return an empty vec)
                            eprintln!("Error parsing inlines: {:?}", e);
                        }
                    };

                },

                _ => {
                    break;
                }
            }

        }

        if paragraphs.len() == 0 {
            None
        } else {
            Some(paragraphs)
        }


    }
    

    // ── Named arg list: (key: value, key: value) ─────────────────────────────
    /// NOTE: This function does not currently support positional argument nor other 
    /// values than strings for the args
    fn parse_args(&mut self) -> Result<Vec<ast::Arg>, ast::ParseError> {
        self.advance(); // consume (
        let mut args: Vec<ast::Arg> = Vec::new();

        loop {
            // skip whitespace tokens
            while self.eat(&lexer::Token::Newline) {}

            if self.eat(&lexer::Token::RParen) { break; }

            // key
            let key = match self.advance() {
                Some(lexer::Token::Ident(k)) => k.clone(),
                Some(lexer::Token::Text(k))  => k.trim().to_string(),
                other => return Err(ast::ParseError::new(format!(
                    "expected argument key, got {:?}", other
                ))),
            };

            // :
            if !self.eat(&lexer::Token::Colon) {
                return Err(ast::ParseError::new(format!(
                    "expected ':' after argument key '{}'", key
                )));
            }

            // value (simple: next text token)
            let value = match self.advance() {
                Some(lexer::Token::Text(v))  => v.trim().to_string(),
                Some(lexer::Token::Ident(v)) => v.clone(),
                other => return Err(ast::ParseError::new(format!(
                    "expected argument value, got {:?}", other
                ))),
            };

            
            args.push(ast::Arg::Named { key, value: ast::Value::Str(value) });

            // optional comma between args
            self.eat(&lexer::Token::Comma);
        }

        Ok(args)
    }


    // DEBUG
    fn debug_current_position(&self) -> String {
        format!("Current: T{} {:?}", self.pos, self.peek().unwrap_or(&lexer::Token::Text("THERE WAS NO TOKEN!".to_string())))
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
        Err(e)  => eprintln!("Parse error: {}", e.message),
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
                assert!(matches!(&inlines[1], ast::Inline::Ref(l) if l.label == "intro"));
            }
            _ => panic!("expected paragraph"),
        }
    }

    #[test]
    fn test_func_call_with_args() {
        let doc = parse("#note(type: warning)[Read this]").unwrap();

        print_blocks(&doc.body);
        
        match &doc.body[0] {
            ast::Block::FuncCall(fc) => {
                assert_eq!(fc.name, "note");
                
                if let ast::Arg::Named { key, value: ast::Value::Str(val_str) } = &fc.args[0] {
                    assert_eq!(key, "type");
                    assert_eq!(val_str, "warning");
                } else {
                    panic!("Expected a Named argument containing a Value::String");
                }
                
                assert!(fc.body.is_some());
            }
            
            _ => panic!("expected func call"),
        }
    }

    #[test]
    fn test_multiple_blocks() {
        let doc = parse("#h1[Title]\nSome text\n#h2[Section]").unwrap();
        assert_eq!(doc.body.len(), 3);
    }
}