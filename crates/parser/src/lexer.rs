#[derive(Debug, PartialEq)]
pub enum Token {
    Hash,
    Ident(String),
    Text(String),
    Star,
    Underscore,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    At(String), // @label references
    Newline,
}

struct Lexer {
    input: Vec<char>,
    pos: usize,
}

impl Lexer {
    fn new(input: &str) -> Self {
        Lexer {
            input: input.chars().collect(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.input.get(self.pos).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.input.get(self.pos).copied();
        self.pos += 1;
        ch
    }

    fn read_ident(&mut self) -> String {
        let mut s = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_alphanumeric() || ch == '_' || ch == '-' {
                s.push(ch);
                self.advance();
            } else {
                break;
            }
        }
        s
    }

    fn read_text(&mut self) -> String {
        let mut s = String::new();
        while let Some(ch) = self.peek() {
            // Stop at any special character
            if matches!(ch, '#' | '*' | '_' | '[' | ']' | '{' | '}' | '@' | '\n') {
                break;
            }
            s.push(ch);
            self.advance();
        }
        s
    }
}

pub fn tokenize(input: &str) -> Vec<Token> {
    let mut lexer = Lexer::new(input);
    let mut tokens = Vec::new();

    while let Some(ch) = lexer.peek() {
        let token = match ch {
            '#' => {
                lexer.advance();
                // Immediately read the identifier that follows
                if lexer.peek().map(|c| c.is_alphabetic()).unwrap_or(false) {
                    let ident = lexer.read_ident();
                    tokens.push(Token::Hash);
                    tokens.push(Token::Ident(ident));
                    continue;
                }
                Token::Hash
            }
            '*' => { lexer.advance(); Token::Star }
            '_' => { lexer.advance(); Token::Underscore }
            '[' => { lexer.advance(); Token::LBracket }
            ']' => { lexer.advance(); Token::RBracket }
            '{' => { lexer.advance(); Token::LBrace }
            '}' => { lexer.advance(); Token::RBrace }
            '\n' => { lexer.advance(); Token::Newline }
            '@' => {
                lexer.advance();
                let label = lexer.read_ident();
                Token::At(label)
            }
            _ => {
                let text = lexer.read_text();
                if text.is_empty() {
                    lexer.advance(); // skip unknown char
                    continue;
                }
                Token::Text(text)
            }
        };
        tokens.push(token);
    }

    tokens
}

pub fn main() {
    let source = "#heading[Hello *world*]\nSee also @intro\n#bold[some _text_]";

    println!("Source:\n  {}\n", source);
    println!("Tokens:");

    let tokens = tokenize(source);
    for token in &tokens {
        println!("  {:?}", token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_function_call() {
        let tokens = tokenize("#heading[Hello]");
        assert_eq!(tokens, vec![
            Token::Hash,
            Token::Ident("heading".to_string()),
            Token::LBracket,
            Token::Text("Hello".to_string()),
            Token::RBracket,
        ]);
    }

    #[test]
    fn test_bold() {
        let tokens = tokenize("*bold*");
        assert_eq!(tokens, vec![
            Token::Star,
            Token::Text("bold".to_string()),
            Token::Star,
        ]);
    }

    #[test]
    fn test_reference() {
        let tokens = tokenize("@my-label");
        assert_eq!(tokens, vec![
            Token::At("my-label".to_string()),
        ]);
    }
}