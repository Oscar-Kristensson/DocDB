use crate::ast::{self, NodeId};

#[derive(Debug, PartialEq, Clone)]
pub enum Token {
    Hash,
    Ident(ast::NodeId),
    Str(String),
    Number(f64), // currently only used in function calls
    Text(String),
    Star,
    Underscore,
    LBracket,
    RBracket,
    LParen,
    RParen,
    Math(ast::Math),
    CodeBlock(ast::CodeBlock),
    InlineCode(String),
    Colon,
    Comma,
    LBrace,
    RBrace,
    At(String), // @label references
    Newline,
    Dash,          // - at line start → unordered list item
    Plus,          // + at line start → ordered list item
    Indent(usize), // generated only at line start
}

enum CommentType {
    Line,
    Block,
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

    /// Reads a character `offset` positions ahead of the cursor, without
    /// consuming it. `peek_forward(0)` is equivalent to `peek()`. Returns
    /// None if that position is at or past the end of input.
    fn peek_forward(&self, offset: usize) -> Option<char> {
        self.input.get(self.pos + offset).copied()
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
    /// # use parser::lexer::Lexer;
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

    fn read_number(&mut self) -> Option<f64> {
        let start_pos = self.pos;
        let mut has_decimal = false;

        while self.pos < self.input.len() {
            let ch = self.input[self.pos];

            if ch.is_ascii_digit() {
                self.pos += 1;
            } else if ch == '.' && !has_decimal {
                // Ensure '.' is followed by a digit (e.g., handles floats like `123.4`
                // without swallowing range syntax `1..2` or method calls `1.to_string()`)
                if self.pos + 1 < self.input.len() && self.input[self.pos + 1].is_ascii_digit() {
                    has_decimal = true;
                    self.pos += 1;
                } else {
                    break;
                }
            } else {
                break;
            }
        }

        // If no digits were consumed, return None
        if start_pos == self.pos {
            return None;
        }

        // Collect consumed characters into a String and parse into f32
        let number_str: String = self.input[start_pos..self.pos].iter().collect();
        number_str.parse::<f64>().ok()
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
    fn read_text(&mut self) -> Result<String, ast::ParseError> {
        let mut s = String::new();
        while let Some(mut ch) = self.peek() {
            // Stop at any special character
            if matches!(
                ch,
                '#' | '*'
                    | '_'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '('
                    | ')'
                    | ':'
                    | ','
                    | '@'
                    | '\n'
                    | '$'
                    | '`'
            ) {
                break;
            }

            // Silently skip \r — the \n that follows (if any) will stop the loop,
            // and a standalone \r also acts as a line ending via the stop condition below
            if ch == '\r' {
                self.advance();
                // Treat a bare \r (not followed by \n) as a line ending too
                if self.peek() != Some('\n') {
                    break;
                }
                continue;
            } else if matches!(ch, ESCAPE_CHAR) {
                self.advance();
                ch = match self.peek() {
                    Some(char) => char,
                    None => break,
                }
            } else if ch == '/' {
                match self.continues_as_comment() {
                    Some(CommentType::Line) => {
                        self.skip_line_comment();
                        continue;
                    }
                    Some(CommentType::Block) => {
                        self.skip_block_comment()?;
                        continue;
                    }
                    None => {}
                }
            }

            s.push(ch);
            self.advance();
        }
        Ok(s)
    }

    fn read_until(&mut self, stop_char: char, allow_escaping: bool) -> String {
        let mut s = String::new();

        while let Some(ch) = self.peek() {
            if allow_escaping && ch == ESCAPE_CHAR {
                self.advance();
                match self.peek() {
                    Some(char) => s.push(char),
                    None => {
                        self.advance();
                        return s;
                    }
                }

                self.advance();
            } else if ch == stop_char {
                return s;
            } else {
                s.push(ch);
                self.advance();
            }
        }

        // Safe fallback: If the stream ends without hitting `stop_char`,
        // return the string we built instead of panicking.
        s
    }

    fn read_until_str(&mut self, stop: &str) -> String {
        let stop_chars: Vec<char> = stop.chars().collect();
        let mut s = String::new();
        loop {
            if self.pos + stop_chars.len() <= self.input.len()
                && self.input[self.pos..self.pos + stop_chars.len()] == stop_chars[..]
            {
                self.advance_step(stop_chars.len() as u64);
                break;
            }
            match self.advance() {
                Some(ch) => s.push(ch),
                None => break, // unterminated fence — return what we have, same fallback style as read_until
            }
        }
        s
    }

    fn skip_line_comment(&mut self) {
        while let Some(ch) = self.peek() {
            if ch == '\n' {
                break;
            } // leave \n for the normal Newline handling
            self.advance();
        }
    }

    fn skip_block_comment(&mut self) -> Result<(), ast::ParseError> {
        loop {
            match self.peek() {
                None => return Err(ast::ParseError::new("Unterminated block comment at EOF")),
                Some('*') => {
                    self.advance();
                    if self.peek() == Some('/') {
                        self.advance();
                        return Ok(());
                    }
                }
                Some(_) => {
                    self.advance();
                }
            }
        }
    }

    fn continues_as_comment(&mut self) -> Option<CommentType> {
        match self.peek_forward(1) {
            Some('/') => Some(CommentType::Line),
            Some('*') => Some(CommentType::Block),
            _ => None,
        }
    }
}

/// Checks whether the token stream indicates the start of a function definition.
///
/// A function entry sequence is identified when the end of the token slice
/// consists of a [`Token::Hash`] followed by any [`Token::Ident`].
///
/// # Parameters
///
/// * `tokens` - A slice of [`Token`]s representing the current token stream.
///
/// # Returns
///
/// * `true` if the last two tokens are `Token::Hash` followed by `Token::Ident(_)`.
/// * `false` if the stream is too short or ends with any other token pattern.
///
/// # Examples
///
/// ```
/// # use parser::lexer::{is_entering_function, Token};
/// # use parser::ast::{self, NodeId};
/// let tokens = vec![
///     Token::Hash,
///     Token::Ident(ast::NodeId::new("my_func")),
/// ];
/// assert!(is_entering_function(&tokens));
///
/// let invalid_tokens = vec![
///     Token::Ident(ast::NodeId::new("my_func")),
///     Token::Hash,
/// ];
/// assert!(!is_entering_function(&invalid_tokens));
/// ```
pub fn is_entering_function(tokens: &[Token]) -> bool {
    matches!(
        &tokens[tokens.len().saturating_sub(2)..],
        [Token::Hash, Token::Ident(_)]
    )
}

/// Expects to be at the current character either "(" or "["
/// The function does not tokenize the included bodies
/// ```kd
///      not tokenized ↴
/// #func(key: "value")[Test]
/// ```
fn tokenize_func_call(lexer: &mut Lexer) -> Result<Vec<Token>, ast::ParseError> {
    let mut out = vec![];

    // Handle the normal arguments
    if lexer.peek() == Some('(') {
        out.push(Token::LParen);
        lexer.advance();

        loop {
            match lexer.peek() {
                Some(')') => {
                    lexer.advance();
                    out.push(Token::RParen);
                    break;
                }
                Some('"') => {
                    lexer.advance();
                    let s = lexer.read_until('"', true);
                    lexer.advance();
                    out.push(Token::Str(s));
                }
                Some(':') => {
                    lexer.advance();
                    out.push(Token::Colon);
                }
                Some(',') => {
                    lexer.advance();
                    out.push(Token::Comma);
                }
                Some(c) if c.is_whitespace() => {
                    lexer.advance();
                }
                Some(c) if c.is_alphabetic() => {
                    let ident = match ast::NodeId::from_str(&lexer.read_ident()) {
                        Ok(ident) => ident,
                        Err(e) => return Err(ast::ParseError::new(e)),
                    };

                    out.push(Token::Ident(ident));
                }
                Some(c) if c.is_ascii_digit() => match lexer.read_number() {
                    Some(number) => out.push(Token::Number(number)),
                    None => {
                        return Err(ast::ParseError::new(format!(
                            "unexpected character '{}' in function argument list could not be read as a number",
                            c
                        )));
                    }
                },

                Some('-') if lexer.peek_forward(1).is_some_and(|c| c.is_ascii_digit()) => {
                    lexer.advance();
                    match lexer.read_number() {
                        Some(n) => out.push(Token::Number(-n)),
                        None => return Err(ast::ParseError::new("expected a number after '-'")),
                    }
                }

                Some(c) => {
                    return Err(ast::ParseError::new(format!(
                        "unexpected character '{}' in function argument list",
                        c
                    )));
                }
                None => {
                    return Err(ast::ParseError::new(
                        "unterminated function argument list at EOF",
                    ));
                }
            }
        }
    }

    Ok(out)
}

/// Tokenizes an input string slice into a sequence of [`Token`]s.
///
/// This function drives the lexical analysis process, scanning through `input`
/// character-by-character to recognize language primitives, including indentation,
/// symbols, headers, math blocks, inline/block code, and standard text.
///
/// # Behavior & Handling
///
/// * **Line Starts:** Tracks line boundaries to conditionally parse list markers
///   (`-`, `+`) or measure leading space indentation via [`Token::Indent`].
/// * **Function Calls:** Evaluates function entry sequences using `is_entering_function`
///   when encountering open parentheses `(`.
/// * **Math Blocks:** Supports single `$` (inline math) and `$$` (block math with optional `<label>`).
/// * **Code Fences:** Parses inline ``` `` ``` and code blocks enclosed with ` ``` `.
///
/// # Parameters
///
/// * `input` - The source text slice to be tokenized.
///
/// # Errors
///
/// Returns an [`ast::ParseError`] if lexical parsing fails, such as encountering
/// an unclosed inline math block before reaching EOF.
///
/// # Examples
///
/// ```rust
/// use parser::lexer::{tokenize, Token};
/// use parser::ast::{self, NodeId};
///
/// let input = "#h1[Test]";
/// let tokens = tokenize(input).unwrap();
/// assert_eq!(
///     tokens,
///     vec![
///         Token::Hash,
///         Token::Ident(NodeId::new("h1")),
///         Token::LBracket,
///         Token::Text("Test".to_string()),
///         Token::RBracket
///     ]
/// );
/// ```
pub fn tokenize(input: &str) -> Result<Vec<Token>, ast::ParseError> {
    let mut lexer = Lexer::new(input);

    let mut tokens = Vec::new();

    // If at the line start (is true even if the line has identation)
    let mut at_line_start = true;

    while let Some(ch) = lexer.peek() {
        // At the start of any line, consume a run of leading spaces (even
        // zero of them — though we only emit a token when there's at least
        // one) as a single Indent(n) token, unconditionally.
        if at_line_start && ch == ' ' {
            let mut count = 0;
            while lexer.peek() == Some(' ') {
                lexer.advance();
                count += 1;
            }
            tokens.push(Token::Indent(count));
            // NOTE: at_line_start stays true here — we've only consumed
            // whitespace, the line hasn't "started" yet in the sense that
            // matters for the '-'/'+' line-start check below.
            continue;
        }

        let token = match ch {
            '#' => {
                lexer.advance();
                // Immediately read the identifier that follows
                if lexer.peek().is_some_and(|c| c.is_alphabetic()) {
                    let ident = match ast::NodeId::from_str(&lexer.read_ident()) {
                        Ok(id) => id,
                        Err(e) => return Err(ast::ParseError::new(e)),
                    };

                    tokens.push(Token::Hash);
                    tokens.push(Token::Ident(ident));

                    continue;
                }
                Token::Hash
            }
            '-' if at_line_start => {
                lexer.advance();
                Token::Dash
            }
            '+' if at_line_start => {
                lexer.advance();
                Token::Plus
            }
            '*' => {
                lexer.advance();
                Token::Star
            }
            '_' => {
                lexer.advance();
                Token::Underscore
            }
            '[' => {
                lexer.advance();
                Token::LBracket
            }
            ']' => {
                lexer.advance();
                Token::RBracket
            }

            '(' if is_entering_function(&tokens) => {
                // It seems like this causes a bug where ( are ignored if not in a func call
                let func_tokens = tokenize_func_call(&mut lexer)?;
                tokens.extend(func_tokens);
                at_line_start = false;
                continue;
            }
            '(' => {
                lexer.advance();
                Token::LParen
            }
            ')' => {
                lexer.advance();
                Token::RParen
            }
            '{' => {
                lexer.advance();
                Token::LBrace
            }
            '}' => {
                lexer.advance();
                Token::RBrace
            }
            '\n' => {
                lexer.advance();
                at_line_start = true;
                tokens.push(Token::Newline);
                continue; // inorder to be able to track if the parser it as a line start
            }
            '\r' => {
                lexer.advance();
                // If it's \r\n, consume the \n as part of the same newline sequence
                if let Some('\n') = lexer.peek() {
                    lexer.advance();
                }
                at_line_start = true;
                tokens.push(Token::Newline);
                continue; // inorder to be able to track if the parser it as a line start
            }
            ',' => {
                lexer.advance();
                Token::Comma
            }
            ':' => {
                lexer.advance();
                Token::Colon
            }
            '@' => {
                lexer.advance();
                let label = lexer.read_ident();
                Token::At(label)
            }

            '/' => {
                match lexer.continues_as_comment() {
                    Some(CommentType::Block) => {
                        lexer.advance_step(2);
                        lexer.skip_block_comment()?;
                        continue; // no token emitted
                    }
                    Some(CommentType::Line) => {
                        lexer.advance_step(2);
                        lexer.skip_line_comment();
                        continue; // no token emitted
                    }
                    _ => {
                        let text = lexer.read_text()?;
                        Token::Text(text) // Is not empty since it must contain '/'
                    }
                }
            }

            '$' => {
                lexer.advance();

                match lexer.peek() {
                    // Block math, checks for second '$'
                    Some('$') => {
                        // Handled the specific '$' character
                        lexer.advance();
                        let raw_math = lexer.read_until('$', false);

                        // Eat the double dollar sign
                        lexer.advance_step(2);

                        // Read a custom label
                        let label: Option<NodeId> = match lexer.peek() {
                            Some('<') => {
                                lexer.advance();
                                Some(
                                    ast::NodeId::from_str(&lexer.read_until('>', false)).map_err(
                                        |e| {
                                            ast::ParseError::new(format!(
                                                "Failed to read custom label for math object: {e}"
                                            ))
                                        },
                                    )?,
                                )
                            }
                            None | Some(_) => None,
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
                        let raw_math = lexer.read_until('$', false);
                        lexer.advance();
                        Token::Math(ast::Math {
                            content: raw_math,
                            id: None,
                            label: None,
                            is_block: false,
                        })
                    }
                    None => {
                        return Err(ast::ParseError::new(
                            "Unterminated inline math block at EOF",
                        ));
                    }
                }
            }

            '`' => {
                lexer.advance();
                if lexer.peek() == Some('`') && lexer.input.get(lexer.pos + 1) == Some(&'`') {
                    // Block code
                    lexer.advance_step(2); // eat the other two backticks

                    // optional language tag right after the fence, e.g. ```rust
                    let language = {
                        let lang = lexer.read_ident();
                        if lang.is_empty() { None } else { Some(lang) }
                    };

                    // skip anything else on the fence line, then eat the newline
                    while matches!(lexer.peek(), Some(c) if c != '\n') {
                        lexer.advance();
                    }
                    if lexer.peek() == Some('\n') {
                        lexer.advance();
                    }

                    let mut content = lexer.read_until_str("```");
                    if content.ends_with('\n') {
                        content.pop();
                    } // drop the newline right before the closing fence

                    Token::CodeBlock(ast::CodeBlock { language, content })
                } else {
                    // Inline code
                    let content = lexer.read_until('`', false);
                    lexer.advance(); // closing `
                    Token::InlineCode(content)
                }
            }

            // If it is not a syntactiaclly important token, read as text
            _ => {
                let text = lexer.read_text()?;
                if text.is_empty() {
                    lexer.advance(); // skip unknown char
                    continue;
                }

                Token::Text(text)
            }
        };
        tokens.push(token);
        at_line_start = false;
    }

    Ok(tokens)
}

#[cfg(debug_assertions)]
pub fn print_tokens(tokens: &Vec<Token>) {
    let mut i: u32 = 0;
    for token in tokens {
        println!("{}: \t {:?}", i, token);
        i += 1;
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
            Token::Dash => "-".to_string(),
            Token::Plus => "+".to_string(),
            Token::Indent(level) => " ".repeat(level).to_string(),

            // Ownership helper: takes the inner string out directly
            Token::Ident(s) => s.0,
            Token::Text(s) | Token::Str(s) => s,
            Token::Number(f) => format!("{}", f),
            Token::At(s) => format!("@{}", s),
            Token::Math(s) => format!("Math({})", s.content),
            Token::CodeBlock(cb) => format!("CodeBlock({:?}, {})", cb.language, cb.content),
            Token::InlineCode(s) => format!("`{}`", s),
        }
    }

    pub fn get_newlines_count(&self) -> usize {
        match self {
            Token::Newline => 1,
            Token::Math(m) => count_newlines(&m.content),
            _ => 0,
        }
    }
}

fn count_newlines(string: &str) -> usize {
    string.bytes().filter(|&b| b == b'\n').count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_function_call() {
        let tokens = tokenize("#heading[Hello]").unwrap();
        assert_eq!(
            tokens,
            vec![
                Token::Hash,
                Token::Ident(ast::NodeId::from_str("heading").unwrap()),
                Token::LBracket,
                Token::Text("Hello".to_string()),
                Token::RBracket,
            ]
        );
    }

    #[test]
    fn test_bold() {
        let tokens = tokenize("*bold*").unwrap();
        assert_eq!(
            tokens,
            vec![Token::Star, Token::Text("bold".to_string()), Token::Star,]
        );
    }

    #[test]
    fn test_reference() {
        let tokens = tokenize("@my-label").unwrap();
        assert_eq!(tokens, vec![Token::At("my-label".to_string()),]);
    }

    #[test]
    fn test_is_entering_function() {
        let tokens = vec![
            Token::Hash,
            Token::Ident(ast::NodeId::from_str("IdentifierName").unwrap()),
        ];
        assert!(is_entering_function(&tokens))
    }

    #[test]
    fn test_read_number_valid() {
        let source = "148.34";
        let mut lexer = Lexer::new(source);
        assert_eq!(lexer.read_number(), Some(148.34));
    }

    #[test]
    fn line_comment_is_stripped() {
        let tokens = tokenize("hello // comment\nworld").unwrap();
        // expect Text("hello "), Newline, Text("world") — no comment residue
        assert_eq!(
            tokens,
            vec![
                Token::Text("hello ".to_string()),
                Token::Newline,
                Token::Text("world".to_string())
            ]
        )
    }

    #[test]
    fn block_comment_is_stripped() {
        let tokens = tokenize("a /* comment */ b").unwrap();
        assert_eq!(tokens, vec![Token::Text("a  b".to_string())])
    }

    #[test]
    fn block_comment_spans_newlines() {
        let tokens = tokenize("a /* multi\nline */ b").unwrap();
        // should NOT produce a Newline token for the one inside the comment
        assert_eq!(tokens, vec![Token::Text("a  b".to_string())]);
    }

    #[test]
    fn unterminated_block_comment_errors() {
        assert!(tokenize("a /* oops").is_err());
    }

    #[test]
    fn slash_still_works() {
        let tokens = tokenize("this is very/really good").unwrap();
        assert_eq!(
            tokens,
            vec![Token::Text("this is very/really good".to_string())]
        )
    }

    #[test]
    fn parentheses_works() {
        let tokens = tokenize("This is a (good) test").unwrap();
        assert_eq!(
            tokens,
            [
                Token::Text("This is a ".to_string()),
                Token::LParen,
                Token::Text("good".to_string()),
                Token::RParen,
                Token::Text(" test".to_string())
            ]
        )
    }

    /*  NOTE: Should be added in future
    #[test]
    fn comment_inside_func_call_args() {
        let tokens = tokenize(r#"#fig(caption: "cat" /* was kitten */
    , label: "x")"#).unwrap();
    }
    */
}
