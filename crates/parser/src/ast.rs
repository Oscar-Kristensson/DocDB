use serde::Serialize;

// ── The top level ────────────────────────────────────────────────────────────

/// A complete parsed document.
#[derive(Debug)]
pub struct Document {
    // pub metadata: Vec<MetaEntry>,   // #set / frontmatter key-value pairs
    pub body: Vec<Block>,       // top-level blocks, in order
}

impl Document {
    pub fn to_string(&self) -> String {
        let mut string = String::from("");
        let mut counter = 0;
        for block in &self.body {
            let block_string = block.to_string();
            string += &format!("\nBLCK{}{}", counter, block_string);
            counter += 1;
        };

        string

    }

    /// Merges several parsed documents into one, concatenating their
    /// top-level blocks in the order the documents were given (i.e. in
    /// `source_files` order, since each `Document` came from one file).
    ///
    /// Consumes the `Vec<Document>` rather than borrowing, since `Block`
    /// doesn't implement `Clone` (see the manual clone helpers commented
    /// out in `json.rs` — that was a deliberate omission, not an
    /// oversight), so merging has to take ownership of each document's
    /// blocks rather than copying them.
    ///
    /// Intended to run *before* `semantic::resolve`: resolving once on the
    /// merged body means labels and `@ref`s are checked across the whole
    /// book rather than per-file, which is what you want for cross-file
    /// references. Resolving each file separately first and merging
    /// `ResolvedDocument`s afterward is a different, harder problem (you'd
    /// need to merge symbol tables and detect duplicate labels across
    /// files) — this function does not attempt that.
    pub fn merge_document_array(documents: Vec<Document>) -> Document {
        let body = documents
            .into_iter()
            .flat_map(|doc| doc.body)
            .collect();

        Document { body }
    }

}

// ── Block-level nodes ─────────────────────────────────────────────────────────
// These are things that stack vertically: headings, paragraphs, lists, etc.

#[derive(Debug, Serialize, Clone, PartialEq)]
pub enum Block {
    Heading(Heading),
    Paragraph(Vec<Inline>),     // a paragraph is just a run of inline content
    CodeBlock(CodeBlock),
    List(List),
    FuncCall(FuncCall),         // e.g. #figure[...] used at block level
    BlockMath(Math),
    Table(Table),
}

impl From<Vec<Inline>> for Block {
    fn from(inlines: Vec<Inline>) -> Self {
        Block::Paragraph(inlines)
    }
}



#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Heading {
    pub level:  u8,                 // 1–6
    pub body:   Vec<Inline>,
    pub id:     Option<NodeId>,     // assigned by semantic pass
    pub label:  Option<String>      // explicit or auto-slug
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct CodeBlock {
    pub language: Option<String>,   // e.g. Some("rust")
    pub content:  String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct List {
    pub ordered: bool,
    pub items:   Vec<Vec<Block>>,   // each item can itself contain blocks
}

#[derive(Debug, Serialize, PartialEq, Clone)]
pub struct Math {
    pub content: String,
    pub id: Option<NodeId>,
    pub label: Option<String>, 
    pub is_block: bool,
}


#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Table {
    pub columns: usize,
    pub header_rows: usize,
    pub rows: Vec<Vec<Vec<Block>>>,  // row -> cell -> cell content
    pub id: Option<NodeId>,
    pub label: Option<String>,
}

// ── Inline nodes ──────────────────────────────────────────────────────────────
// These flow horizontally inside a paragraph or heading.

#[derive(Debug, Serialize, Clone, PartialEq)]
pub enum Inline {
    Text(String),
    Bold(Vec<Inline>),          // *...*
    Italic(Vec<Inline>),        // _..._
    Code(String),               // `...`
    InlineMath(String),         // $...$
    Ref(Ref),                   // @some-label
    FuncCall(FuncCall),         // #link[...] used inline
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Ref {
    pub label:    String,           // the raw label, e.g. "intro"
    pub resolved: Option<NodeId>,   // filled in by the semantic pass (TBD)
}

// ── Function calls ────────────────────────────────────────────────────────────
// Covers both #heading[...] and #figure(caption: "x")[...]

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct FuncCall {
    pub name:   String,
    pub args:   Vec<Arg>,           // positional or named arguments
    pub body:   Option<Vec<Block>>, // the [...] content blocks, if present
    pub id:     Option<NodeId>
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub enum Arg {
    Positional(Value),
    Named { key: String, value: Value },
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Ident(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Content(Vec<Block>),        // a nested [...] block as a value
}

impl Value {
    pub fn to_string_representation(&self) -> String {
        match self {
            Value::Str(s) | Value::Ident(s) => s.clone(),
            Value::Int(i) => i.to_string(),
            Value::Float(f) => f.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Content(c) => format!("Content (len={})", c.len()),
        }
    }
}

// ── Metadata ──────────────────────────────────────────────────────────────────

pub struct MetaEntry {
    pub key:   String,
    pub value: Value,
}

// ── DB identity ───────────────────────────────────────────────────────────────

/// Stable identifier for a node in the knowledge DB.
/// Could be a content hash, a slug, or a UUID.
#[derive(Debug, Serialize, PartialEq, Clone)]
pub struct NodeId(pub String);


















// ── Errors  ───────────────────────────────────────────────────────────────────

#[derive(Debug)]
pub struct ParseError {
    pub message: String,
    line_number: u64, // 0 indicates unkown
}

impl ParseError {
    pub fn new(msg: impl Into<String>) -> Self {
        ParseError { message: msg.into(), line_number: 0 }
    }

    pub fn get_line_number(&self) -> Option<u64> {
        if self.line_number == 0 {
            None
        } else {
            Some(self.line_number)
        }
    }
    
    pub fn set_line_number(&mut self, line_number: u64) {
        self.line_number = line_number;
    }
}

pub trait DocDBError {
    fn get_printable_message(&self) -> String;
}

impl DocDBError for ParseError {

    fn get_printable_message(&self) -> String {
        let line_number_string = match self.line_number {
            0 => String::new(),
            value => format!("at line {}", value)
        };
        format!("ParseError: {} {}", self.message, line_number_string)
    }
}




/*
// ═════════════════════════════════════════════════════════════════════════════
// Concrete example: what the AST looks like for this source:
//
//   #heading[Hello *world*]
//   See also @intro
// ═════════════════════════════════════════════════════════════════════════════

fn example_ast() -> Document {
    Document {
        // metadata: vec![],
        body: vec![
            // #heading[Hello *world*]
            Block::Heading(Heading {
                level: 1,
                body: vec![
                    Inline::Text("Hello ".into()),
                    Inline::Bold(vec![
                        Inline::Text("world".into()),
                    ]),
                ],
            }),

            // See also @intro
            Block::Paragraph(vec![
                Inline::Text("See also ".into()),
                Inline::Ref(Ref {
                    label:    "intro".into(),
                    resolved: None,   // None until semantic pass runs
                }),
            ]),
        ],
    }
}
     */



// String conversions
impl Block {
    pub fn to_string(&self) -> String {
        let string: String = match self {
            Block::Heading(Heading { level, body, id, label }) => {
                format!("Heading (L{}, id: {:?}, label: {:?}): {:?}", level, id, label, body)
            },
            Block::Table(Table {columns, header_rows, rows: _, id, label }) => {
                format!("Table (Columns: {}, id: {:?}, label: {:?}, Header rows: {})", columns, id, label, header_rows) // NOTE: TBD Improve the to string conversion 
            },
            Block::Paragraph(body) => {
                format!("Paragraph {:?}", body)
            },
            Block::CodeBlock(CodeBlock { language, content }) => {
                let language: String = match language {
                    Some(string) => string.clone(),
                    None => String::from("Unkown"),
                };
                format!("CodeBlock (Language: {}): \n {:?}", language, content)
            },
            Block::List(List { ordered, items }) => {
                format!("List (ordered: {}): {:?}", ordered, items)
            },
            Block::FuncCall(FuncCall { name, args, body, id:_ }) => {
                let mut body_buffer = String::from("");

                if let Some(blocks) = body.as_ref() {
                    for content in blocks {
                        body_buffer += "Block \n";
                        body_buffer += &content.to_string();
                    }
                    format!("{} ({:?}): {:?}", name, args, body_buffer)
                } else {
                    String::from("<Body: Empty>")
                }
            }

            Block::BlockMath(math) => { // Math { content, id, label}
                assert!(math.is_block, "The math must be a block since it is in the block enum");
                

                let label_string = match &math.label {
                    Some(string) => string,
                    None => &"No label".to_string(),
                };
                
                let id_string = match &math.id {
                    Some(value) => &value.0,
                    None => &String::new(),
                };

                format!("(id: {}, label: {}): {}", id_string, label_string, math.content)
            },

        };

            
            
        string
    }
}





/// Converts a vector of Inline elements into a single plain text String.
pub fn inlines_to_plain_text(inlines: &[Inline]) -> String {
    let mut buffer = String::new();
    append_inlines_to_buf(inlines, &mut buffer);
    buffer
}

/// Helper function to prevent unnecessary allocations by reusing a string buffer.
fn append_inlines_to_buf(inlines: &[Inline], buf: &mut String) {
    for inline in inlines {
        match inline {
            Inline::Text(text) | Inline::Code(text) | Inline::InlineMath(text) => {
                buf.push_str(text);
            }
            Inline::Bold(nested) | Inline::Italic(nested) => {
                append_inlines_to_buf(nested, buf);
            }
            Inline::Ref(reference) => {
                // Adjust based on your actual Ref struct definition
                buf.push_str(&format!("@{}", reference.label));
            }
            Inline::FuncCall(_func) => {
                // Handle or skip function calls as needed
            }
        }
    }
}