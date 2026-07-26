//! # DocDB — Parser Crate
//!
//! A compiler front end for a lightweight markup language with syntax
//! inspired by [Typst](https://typst.app). This crate turns raw source
//! text into a structured [`ast::Document`], which downstream tooling can
//! then compile into different output targets (e.g. LaTeX, or the
//! project's custom DocDB format).
//!
//! ## Pipeline
//!
//! ```text
//! source text  ──▶  lexer::tokenize  ──▶  Vec<Token>  ──▶  parser::parse  ──▶  ast::Document  ──▶  ast::Document
//! ```
//!
//! - [`lexer`] — Converts raw text into a flat stream of [`lexer::Token`]s.
//!   Handles plain text runs, formatting markers (`*`, `_`), structural
//!   delimiters (`[`, `]`, `(`, `)`), references (`@label`), and escaping
//!   via `\`.
//! - [`parser`] — A hand-written recursive-descent parser that consumes the
//!   token stream and builds the AST. Reports errors via [`parser::ParseError`]
//!   with approximate line numbers and surrounding token context.
//! - [`ast`] — Defines the tree structure produced by parsing: [`ast::Document`]
//!   → [`ast::Block`] (headings, paragraphs, function calls, ...) →
//!   [`ast::Inline`] (text, bold, italic, references, ...).
//!
//! ## Quick example
//!
//! ```ignore
//! let source = "#h1[Hello]\nSee also @intro.";
//! let doc = parser::parse(source)?;
//! ```
//!
//! ## Syntax at a glance
//!
//! | Syntax                  | Produces                          |
//! |--------------------------|------------------------------------|
//! | `#h1[...]` – `#h6[...]`  | [`ast::Block::Heading`]            |
//! | `*text*`                 | [`ast::Inline::Bold`]               |
//! | `_text_`                 | [`ast::Inline::Italic`]             |
//! | `@label`                 | [`ast::Inline::Ref`]                |
//! | `#name(key: val)[body]`  | [`ast::Block::FuncCall`] / [`ast::Inline::FuncCall`] |
//!
//! See [`parser`] for full parsing behavior and [`ast`] for the complete
//! node reference.
//!
//! ## Status
//!
//! This crate currently implements the lexer and parser only. Some AST
//! nodes — [`ast::Block::CodeBlock`], [`ast::Block::List`], and
//! [`ast::Block::BlockMath`] — are defined but not yet produced by the
//! parser. Output generation (LaTeX, knowledge DB) and the reader
//! framework live outside this crate and are not yet implemented.

pub mod lexer;
pub mod ast;
pub mod parser;
pub mod registry;
pub mod semantic;
pub mod lower;

pub fn add(left: u64, right: u64) -> u64 {
    left + right
}

#[cfg(test)]
mod tests {
//    use std::fs;


    use crate::ast::Block::Paragraph;

use super::*;
    /*

    struct TestDocumentData {
        test_data: String,
        expected_data: String,
    }


    fn load_test_document(path: &str) -> TestDocumentData {
        
        let contents = fs::read_to_string(path);
        println!("Current working dir: {}", std::env::current_dir().unwrap().display());
        match contents {
            Ok(string) => {
                let mut parts_iterator = string.split("#begin expected");
                let test_data = parts_iterator.next().unwrap_or("");
                let expected_data = parts_iterator.next().unwrap_or("");

                println!("Test data: \n{}", test_data);

                TestDocumentData {
                    test_data: String::from(test_data),
                    expected_data: String::from(expected_data),
                }
            },
            Err(e) => panic!("Failed to load test document: {}", e),
        }
    }


    use std::error::Error;

    // Change the helper to return a Result
    fn string_test_document(path: &str, debug_write: bool) -> Result<(), Box<dyn Error>> {
        let data: TestDocumentData = load_test_document(path);

        // If parsing fails, it returns the error early
        let parsed = parser::parse(&data.test_data)
            .map_err(|e| format!("Error during parsing: \n\t{}", e.message))?;
        
        let parsed_string = parsed.to_string();

        if debug_write {
            fs::write("testtestout1.txt", &parsed_string).unwrap();
        }

        assert_eq!(
            parsed_string.replace("\r\n", "\n"), 
            data.expected_data.replace("\r\n", "\n")
        );

        Ok(())
    }
    
    #[test]
    fn simple_document_test() -> Result<(), Box<dyn Error>> {
        string_test_document("tests/simple.test", false)
    }

    #[test]
    fn special_tokens_test() -> Result<(), Box<dyn Error>> {
        string_test_document("tests/special_characters.test", true)
    } */


    #[test]
    fn it_works() {
        let result = add(2, 2);
        assert_eq!(result, 4);
    }

    #[test]
    fn escape_character_test() {
        let source = r"\#test This is an escape character test \@";
        let document = parser::parse(source).unwrap();
        println!("D{:?}", document);

        assert_eq!(document.body.len(), 1);

        let block = &document.body[0];


        let paragraph = match &block {
            Paragraph(p) => p,
            _ => panic!("Text is expected to be a paragraph")
        };

        assert_eq!(paragraph.len(), 1);
        
        let text = match &paragraph[0] {
            ast::Inline::Text(string) => string,
            _ => panic!("Paragraph must contain text")
        };

        assert_eq!(text, &r"#test This is an escape character test @".to_string());
        
        



        


        
    }
}
