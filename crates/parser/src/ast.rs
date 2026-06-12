// ── The top level ────────────────────────────────────────────────────────────

/// A complete parsed document.
#[derive(Debug)]
pub struct Document {
    // pub metadata: Vec<MetaEntry>,   // #set / frontmatter key-value pairs
    pub body:     Vec<Block>,       // top-level blocks, in order
}

// ── Block-level nodes ─────────────────────────────────────────────────────────
// These are things that stack vertically: headings, paragraphs, lists, etc.

#[derive(Debug)]
pub enum Block {
    Heading(Heading),
    Paragraph(Vec<Inline>),     // a paragraph is just a run of inline content
    CodeBlock(CodeBlock),
    List(List),
    FuncCall(FuncCall),         // e.g. #figure[...] used at block level
}

impl From<Vec<Inline>> for Block {
    fn from(inlines: Vec<Inline>) -> Self {
        Block::Paragraph(inlines)
    }
}

#[derive(Debug)]
pub struct Heading {
    pub level: u8,          // 1–6
    pub body:  Vec<Inline>,
}

#[derive(Debug)]
pub struct CodeBlock {
    pub language: Option<String>,   // e.g. Some("rust")
    pub content:  String,
}

#[derive(Debug)]
pub struct List {
    pub ordered: bool,
    pub items:   Vec<Vec<Block>>,   // each item can itself contain blocks
}

// ── Inline nodes ──────────────────────────────────────────────────────────────
// These flow horizontally inside a paragraph or heading.

#[derive(Debug)]
pub enum Inline {
    Text(String),
    Bold(Vec<Inline>),          // *...*
    Italic(Vec<Inline>),        // _..._
    Code(String),               // `...`
    Ref(Ref),                   // @some-label
    FuncCall(FuncCall),         // #link[...] used inline
}

#[derive(Debug)]
pub struct Ref {
    pub label:    String,           // the raw label, e.g. "intro"
    pub resolved: Option<NodeId>,   // filled in by the semantic pass
}

// ── Function calls ────────────────────────────────────────────────────────────
// Covers both #heading[...] and #figure(caption: "x")[...]

#[derive(Debug)]
pub struct FuncCall {
    pub name:   String,
    pub args:   Vec<Arg>,           // positional or named arguments
    pub body:   Option<Vec<Block>>, // the [...] content blocks, if present
}

#[derive(Debug)]
pub enum Arg {
    Positional(Value),
    Named { key: String, value: Value },
}

#[derive(Debug)]
pub enum Value {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Content(Vec<Block>),        // a nested [...] block as a value
}

// ── Metadata ──────────────────────────────────────────────────────────────────

pub struct MetaEntry {
    pub key:   String,
    pub value: Value,
}

// ── DB identity ───────────────────────────────────────────────────────────────

/// Stable identifier for a node in the knowledge DB.
/// Could be a content hash, a slug, or a UUID.
#[derive(Debug)]
pub struct NodeId(String);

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
