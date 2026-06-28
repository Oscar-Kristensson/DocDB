use crate::ast;

#[derive(Debug, PartialEq, Clone)]
pub enum Token {
    Hash,
    Ident(String),
    Text(String),
    Star,
    Underscore,
    LBracket,
    RBracket,
    LParen,
    RParen,
    Math(ast::Math),
    Colon,
    Comma,
    LBrace,
    RBrace,
    At(String), // @label references
    Newline,
}


pub const ESCAPE_CHAR: char = '\\';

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

    /// Reads the next character. Returns None if the lexer is at the end.
    fn peek(&self) -> Option<char> {
        self.input.get(self.pos).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.input.get(self.pos).copied();
        self.pos += 1;
        ch
    }

    fn advance_step(&mut self, steps: u64) {
        for _ in 0..steps {
            self.advance();
        }    
    }

    /// Reads an identifier from the current position in the token stream.
    ///
    /// This method continuously peeks at the next character in the stream. If the 
    /// character is valid for an identifier, it appends it to a string and advances 
    /// the stream's position. The process stops as soon as a non-identifier character 
    /// or the end of the input is encountered.
    ///
    /// # Definition of an Identifier
    /// A character is considered part of an identifier if it matches any of the following:
    /// * It is alphanumeric (`a-z`, `A-Z`, `0-9`).
    /// * It is an underscore (`_`).
    /// * It is a hyphen (`-`).
    ///
    /// # Returns
    /// Returns a [`String`] containing the characters of the parsed identifier. 
    /// If the next character in the stream is not a valid identifier character, 
    /// an empty string is returned.
    ///
    /// # Examples
    /// Assuming a lexer initialized with the string `"foo-bar_123 extra"`:
    ///
    /// ```ignore
    /// let mut lexer = Lexer::new("foo-bar_123 extra");
    /// let ident = lexer.read_ident();
    /// 
    /// assert_eq!(ident, "foo-bar_123");
    /// // The next character available in the lexer will now be the space ' '
    /// ```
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



    /// Reads a block of plain text from the current position in the stream.
    ///
    /// This method continuously peeks at the next character and appends it to a 
    /// string, advancing the stream as it goes. It acts as a consumer for literal 
    /// text, stopping immediately when it encounters a character that has special 
    /// meaning in the syntax (such as formatting tokens or structural delimiters).
    ///
    /// # Special Characters (Stop Conditions)
    /// The parsing loop will terminate without consuming the character if it matches 
    /// any of the following:
    /// * Markdown/Formatting syntax: `#`, `*`, `_`
    /// * Brackets/Links/Objects: `[`, `]`, `{`, `}`
    /// * Identifiers/Directives: `@`
    /// * Control characters: Newlines (`\n`)
    ///
    /// # Returns
    /// Returns a [`String`] containing all the plain text characters read up to 
    /// the first special character or the end of the input. Returns an empty string 
    /// if the stream starts immediately with a special character.
    ///
    /// # Examples
    /// Assuming a lexer initialized with the string `"Hello, world! #heading"`:
    ///
    /// ```ignore
    /// let mut lexer = Lexer::new("Hello, world! #heading");
    /// let text = lexer.read_text();
    /// 
    /// assert_eq!(text, "Hello, world! ");
    /// // The next character available to peek will be '#'
    /// ```
    fn read_text(&mut self) -> String {
        let mut s = String::new();
        while let Some(mut ch) = self.peek() {
            // Stop at any special character
            if matches!(ch, '#' | '*' | '_' | '[' | ']' | '{' | '}'| '(' | ')' | ':' | ',' | '@' | '\n' | '$' ) {
                break;
            }

            if matches!(ch, ESCAPE_CHAR) {
                self.advance();
                ch = match self.peek() {
                    Some(char) => char,
                    None => break,
                }
            }
            s.push(ch);
            self.advance();
        }
        s
    }

    fn read_until(&mut self, stop_char: char) -> String {
        let mut s = String::new();

        while let Some(ch) = self.peek() {
            match ch {
                c if c == stop_char => {
                    return s;
                },

                ESCAPE_CHAR => {
                    // Handle escape logic
                    self.advance();
                    match self.peek() {
                        Some(char) => s.push(char),
                        None => {
                            self.advance();
                            return s
                        },
                    }

                    self.advance();
                },

                _ => {
                    // Handle normal char
                    s.push(ch);
                    self.advance();
                }
            }
        }

        // Safe fallback: If the stream ends without hitting `stop_char`, 
        // return the string we built instead of panicking.        
        s
    }

}

pub fn tokenize(input: &str) -> Result<Vec<Token>, ast::ParseError> {
    let mut lexer = Lexer::new(input);
    let mut tokens = Vec::new();



    while let Some(ch) = lexer.peek() {
        let token = match ch {
            '#' => {
                lexer.advance();
                // Immediately read the identifier that follows
                if lexer.peek().is_some_and(|c| c.is_alphabetic()) {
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

            '(' => { lexer.advance(); Token::LParen }
            ')' => { lexer.advance(); Token::RParen }
            '{' => { lexer.advance(); Token::LBrace }
            '}' => { lexer.advance(); Token::RBrace }
            '\n' => {
                lexer.advance();
                Token::Newline
            }
            '\r' => {
                lexer.advance();
                // If it's \r\n, consume the \n as part of the same newline sequence
                if let Some('\n') = lexer.peek() {
                    lexer.advance();
                }
                Token::Newline // Both \r and \r\n result in a Newline token
            }
            ',' => { lexer.advance(); Token::Comma }
            ':' => { lexer.advance(); Token::Colon }
            '@' => {
                lexer.advance();
                let label = lexer.read_ident();
                Token::At(label)
            }

            '$' => { 
                lexer.advance();

                match lexer.peek() {
                    // Block math, checks for second '$'
                    Some('$') => {
                        // Handled the specific '$' character
                        lexer.advance();
                        let raw_math = lexer.read_until('$');

                        // Eat the double dollar sign
                        lexer.advance_step(2);

                        // Read a custom label
                        let label: Option<String> = match lexer.peek() {
                            Some('<') => {
                                lexer.advance();
                                Some(lexer.read_until('>'))
                            },
                            None | Some(_)     => None,
                        };

                        Token::Math(ast::Math {
                            content: raw_math,
                            id: None,
                            label,
                            is_block: true,
                        })

                    }

                    // Inline math
                    Some(_) => {
                        // Handled any other character (digits, whitespace, punctuation)
                        let raw_math = lexer.read_until('$');
                        lexer.advance();
                        Token::Math(ast::Math {
                            content: raw_math,
                            id: None,
                            label: None,
                            is_block: false,
                        })
                    }
                    None => {
                        return Err(ast::ParseError::new("Unterminated inline math block at EOF"));
                    }
                }
            }

            // If it is not a syntactiaclly important token, read as text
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

    Ok(tokens)
}



#[cfg(debug_assertions)]
pub fn print_tokens(tokens: &Vec<Token>) {
    for token in tokens {
        println!("  {:?}", token);
    }
}

// String prints

impl Token {
    pub fn to_string(self) -> String {
        match self {
            Token::Hash => "#".to_string(),
            Token::Star => "*".to_string(),
            Token::Underscore => "_".to_string(),
            Token::LBracket => "[".to_string(),
            Token::RBracket => "]".to_string(),
            Token::LParen => "(".to_string(),
            Token::RParen => ")".to_string(),
            Token::Colon => ":".to_string(),
            Token::Comma => ",".to_string(),
            Token::LBrace => "{".to_string(),
            Token::RBrace => "}".to_string(),
            Token::Newline => "\n".to_string(),
            // Ownership helper: takes the inner string out directly
            Token::Ident(s) | Token::Text(s) => s,
            Token::At(s) => format!("@{}", s),
            Token::Math(s) => format!("Math({})", s.content),
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_function_call() {
        let tokens = tokenize("#heading[Hello]").unwrap();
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
        let tokens = tokenize("*bold*").unwrap();
        assert_eq!(tokens, vec![
            Token::Star,
            Token::Text("bold".to_string()),
            Token::Star,
        ]);
    }

    #[test]
    fn test_reference() {
        let tokens = tokenize("@my-label").unwrap();
        assert_eq!(tokens, vec![
            Token::At("my-label".to_string()),
        ]);
    }
}