use crate::expr;
use serde::Serialize;
use std::ops::Deref;

// ── The top level ────────────────────────────────────────────────────────────

/// A complete parsed document.
#[derive(Debug)]
pub struct Document {
    // pub metadata: Vec<MetaEntry>,   // #set / frontmatter key-value pairs
    pub body: Vec<Block>, // top-level blocks, in order
}

impl Document {
    pub fn to_string(&self) -> String {
        let mut string = String::from("");
        let mut counter = 0;
        for block in &self.body {
            let block_string = block.to_string();
            string += &format!("\n\nBLCK{}{}", counter, block_string);
            counter += 1;
        }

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
        let body = documents.into_iter().flat_map(|doc| doc.body).collect();

        Document { body }
    }
}

// ── Block-level nodes ─────────────────────────────────────────────────────────
// These are things that stack vertically: headings, paragraphs, lists, etc.

#[derive(Debug, Serialize, Clone, PartialEq)]
pub enum Block {
    Heading(Heading),
    Paragraph(Vec<Inline>), // a paragraph is just a run of inline content
    CodeBlock(CodeBlock),
    List(List),
    FuncCall(FuncCall), // e.g. #figure[...] used at block level
    BlockMath(Math),
    Table(Table),
    Image(Image),
    EnvCommon(EnvCommon), // includes definitions, theorems etc
    Note(Note),
    Plot(Plot),
}

impl From<Vec<Inline>> for Block {
    fn from(inlines: Vec<Inline>) -> Self {
        Block::Paragraph(inlines)
    }
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Heading {
    pub level: u8, // 1–6
    pub body: Vec<Inline>,
    pub id: Option<NodeId>,    // assigned by semantic pass
    pub label: Option<NodeId>, // explicit or auto-slug
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Image {
    pub src: String,
    pub caption: Option<String>,
    pub id: Option<NodeId>,    // assigned by semantic pass
    pub label: Option<NodeId>, // explicit or auto-slug
    pub height: Option<usize>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct CodeBlock {
    pub language: Option<String>, // e.g. Some("rust")
    pub content: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct List {
    pub ordered: bool,
    pub items: Vec<Vec<Block>>, // each item can itself contain blocks
}

#[derive(Debug, Serialize, PartialEq, Clone)]
pub struct Math {
    pub content: String,
    pub id: Option<NodeId>,
    pub label: Option<NodeId>,
    pub is_block: bool,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Table {
    pub columns: usize,
    pub header_rows: usize,
    pub rows: Vec<Vec<Vec<Block>>>, // row -> cell -> cell content
    pub id: Option<NodeId>,
    pub label: Option<NodeId>,
}

// ── Theorem-like environments ─────────────────────────────────────────────────
// Numbered/labelable math environments, the same shape LaTeX's amsthm gives
// you (\begin{theorem}[optional title] ... \end{theorem}). Kept as its own
// Block variant (not folded into FuncCall) because it needs the same
// id/label referenceable treatment as Heading and Math, and having a fixed
// `kind` enum lets generators pick the right LaTeX environment name /
// CSS class without string-matching a func-call name.

#[derive(Debug, Serialize, PartialEq, Clone)]
pub enum TheoremKind {
    Theorem,
    Lemma,
    Corollary,
    Proposition,
    Claim,
}

impl TheoremKind {
    /// Human-readable label used as a fallback heading, e.g. "Theorem",
    /// "Lemma" — generators prefix this before an optional custom title.
    pub fn display_name(&self) -> &'static str {
        match self {
            TheoremKind::Theorem => "Theorem",
            TheoremKind::Lemma => "Lemma",
            TheoremKind::Corollary => "Corollary",
            TheoremKind::Proposition => "Proposition",
            TheoremKind::Claim => "Claim",
        }
    }
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub enum EnvType {
    Theorem(Theorem),
    Proof(Proof),
    Definition,
    DeepDive,
    Example,
    Summary,
}

impl EnvType {
    pub fn type_name(&self) -> &'static str {
        match self {
            EnvType::Definition => "definition",
            EnvType::Theorem(_) => "theorem",
            EnvType::Proof(_) => "proof",
            EnvType::DeepDive => "deep_dive",
            EnvType::Example => "example",
            EnvType::Summary => "summary",
        }
    }

    // This is temporary since the compiler should be able to handle multiple languages
    pub fn display_name(&self) -> &'static str {
        match self {
            EnvType::Definition => "Definition",
            EnvType::Theorem(_) => "Theorem",
            EnvType::Proof(_) => "Proof",
            EnvType::DeepDive => "Deep Dive",
            EnvType::Example => "Example",
            EnvType::Summary => "Summary",
        }
    }
}

impl TryFrom<&str> for EnvType {
    type Error = &'static str;

    fn try_from(s: &str) -> Result<Self, Self::Error> {
        match s {
            "definition" => Ok(EnvType::Definition),
            "deep_dive" => Ok(EnvType::DeepDive),
            "example" => Ok(EnvType::Example),
            "summary" => Ok(EnvType::Summary),
            _ => Err("Unknown environment type"),
        }
    }
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct EnvCommon {
    pub body: Vec<Block>,      // the parser expects this to be the only body
    pub id: Option<NodeId>,    // assigned by semantic pass
    pub label: Option<NodeId>, // explicit or auto-slug
    pub title: Option<Vec<Inline>>,
    #[serde(flatten)]
    pub t: EnvType,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Theorem {
    pub kind: TheoremKind,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Proof {
    /// The theorem-like env this proves: `#proof(of: pyth)[...]`
    pub of: Option<Ref>,
}

pub trait EnvCommonT {
    fn title(&self) -> Option<Vec<Inline>>;
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Note {
    pub body: Vec<Block>,
    pub title: Option<String>,
}

/// A marked "important word/term" (begrepp). Mirrors Heading's id/label
/// pattern so it can be registered in the symbol table and later linked to
/// or collected into a glossary index — unlike Bold/Italic, which are pure
/// styling with no semantic identity.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Concept {
    pub name: String, // the marked text, e.g. "mitokondrie", should probably be changed to content
    pub id: Option<NodeId>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Plot {
    pub dim: u8, // 2 or 3, inferred from the series by lower_plot
    pub x: Axis,
    pub y: Axis,
    pub z: Option<Axis>, // Some only when dim == 3
    pub series: Vec<Series>,
    pub params: Vec<PlotParam>,
    pub caption: Option<String>,
    pub height: Option<usize>,
    pub id: Option<NodeId>, // assigned by semantic pass
    pub label: Option<NodeId>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Axis {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub label: Option<String>,
    pub log: bool,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub enum Series {
    Function {
        expr: expr::Expr,
        domain: Option<(f64, f64)>,
        style: Style,
    },
    Parametric {
        x: expr::Expr,
        y: expr::Expr,
        t: (f64, f64),
        style: Style,
    },
    Points {
        points: Vec<(f64, f64)>,
        style: Style,
    },
    // 3D
    Surface {
        expr: expr::Expr,
        x: (f64, f64),
        y: (f64, f64),
        style: Style,
    }, // z = f(x, y)
    ParamSurface {
        x: expr::Expr,
        y: expr::Expr,
        z: expr::Expr,
        u: (f64, f64),
        v: (f64, f64),
        style: Style,
    },
    Curve3D {
        x: expr::Expr,
        y: expr::Expr,
        z: expr::Expr,
        t: (f64, f64),
        style: Style,
    },

    // Vectors (arrows) and vector fields
    Vector {
        x: expr::Expr,
        y: expr::Expr, // origin
        dx: expr::Expr,
        dy: expr::Expr, // direction
        style: Style,
    },
    Vector3D {
        x: expr::Expr,
        y: expr::Expr,
        z: expr::Expr,
        dx: expr::Expr,
        dy: expr::Expr,
        dz: expr::Expr,
        style: Style,
    },
    VectorField {
        dx: expr::Expr,
        dy: expr::Expr, // functions of x, y (+ params)
        x: (f64, f64),
        y: (f64, f64),
        nx: usize,
        ny: usize,
        scale: Option<f64>, // None = auto-fit to the grid spacing
        style: Style,
    },
    VectorField3D {
        dx: expr::Expr,
        dy: expr::Expr,
        dz: expr::Expr,
        x: (f64, f64),
        y: (f64, f64),
        z: (f64, f64),
        nx: usize,
        ny: usize,
        nz: usize,
        scale: Option<f64>,
        style: Style,
    },
}

#[derive(Debug, Serialize, Clone, PartialEq, Default)]
pub struct Style {
    pub color: Option<Color>,
    pub width: Option<f64>, // line width in pt
    pub dash: Dash,
    pub opacity: Option<f64>,   // 0.0..=1.0
    pub fill: Option<Fill>,     // None = no fill
    pub marker: Option<Marker>, // points / scatter
    pub legend: Option<String>, // legend entry name
}

#[derive(Debug, Serialize, Clone, PartialEq, Default)]
pub enum Dash {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub enum Fill {
    ToSelf,     // closed shapes: circle, polygon
    ToAxis,     // area under a curve
    ToPrevious, // area between this series and the previous one
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub enum Marker {
    Circle,
    Square,
    Cross,
    Triangle,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Color(pub String); // normalized "#rrggbb"

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct PlotParam {
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
}

// ── Inline nodes ──────────────────────────────────────────────────────────────
// These flow horizontally inside a paragraph or heading.

#[derive(Debug, Serialize, Clone, PartialEq)]
pub enum Inline {
    Text(String),
    Bold(Vec<Inline>),   // *...*
    Italic(Vec<Inline>), // _..._
    Code(String),        // `...`
    InlineMath(String),  // $...$
    Ref(Ref),            // @some-label
    FuncCall(FuncCall),  // #link[...] used inline
    Concept(Concept),
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Ref {
    pub label: NodeId,            // the raw label, e.g. "intro"
    pub resolved: Option<NodeId>, // filled in by the semantic pass (TBD)
}

// ── Function calls ────────────────────────────────────────────────────────────
// Covers both #heading[...] and #figure(caption: "x")[...]

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct FuncCall {
    pub name: NodeId,
    pub args: Vec<Arg>,                  // positional or named arguments
    pub bodies: Option<Vec<Vec<Block>>>, // the [...] content blocks, if present
    pub id: Option<NodeId>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub enum Arg {
    Positional(Value),
    Named { key: String, value: Value },
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Ident(NodeId),
    Int(i64),
    Float(f64),
    Bool(bool),
    Content(Vec<Block>), // a nested [...] block as a value
}

impl Value {
    pub fn to_string_representation(&self) -> String {
        match self {
            Value::Str(s) => s.clone(),
            Value::Ident(s) => s.0.clone(),
            Value::Int(i) => i.to_string(),
            Value::Float(f) => f.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Content(c) => format!("Content (len={})", c.len()),
        }
    }
}

// ── Metadata ──────────────────────────────────────────────────────────────────

pub struct MetaEntry {
    pub key: String,
    pub value: Value,
}

// ── DB identity ───────────────────────────────────────────────────────────────

/// Stable identifier for a node in the knowledge DB.
/// Could be a content hash, a slug, or a UUID.
#[derive(Debug, Serialize, PartialEq, Clone, Eq, Hash)]
pub struct NodeId(pub String);

impl Deref for NodeId {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl NodeId {
    pub fn new(raw: &str) -> Self {
        NodeId(slugify(raw)) // move slugify into ast.rs or a shared module
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn slugify(raw: &str) -> NodeId {
        NodeId(slugify(raw)) // move slugify into ast.rs or a shared module
    }

    pub fn from_str(input: &str) -> Result<NodeId, &'static str> {
        if is_valid_nodeid_alphanumeric(input) {
            Ok(NodeId(input.to_string()))
        } else {
            Err("Input contains invalid characters")
        }
    }
}

fn is_valid_nodeid_alphanumeric(input: &str) -> bool {
    input.chars().all(|c| match c {
        'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '_' | '-' => true,
        _ => false,
    })
}

pub fn slugify(text: &str) -> String {
    let mut slug = String::new();
    let mut lregistry_was_dash = true; // suppress leading dash
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            lregistry_was_dash = false;
        } else if !lregistry_was_dash {
            slug.push('-');
            lregistry_was_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        slug.push_str("untitled");
    }
    slug
}

// ── Errors  ───────────────────────────────────────────────────────────────────
#[derive(Debug)]
pub enum ErrorSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug)]
pub struct ParseError {
    pub message: String,
    line_number: u64, // 0 indicates unkown
}

impl ParseError {
    pub fn new(msg: impl Into<String>) -> Self {
        ParseError {
            message: msg.into(),
            line_number: 0,
        }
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
            value => format!("at line {}", value),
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
            Block::Heading(Heading {
                level,
                body,
                id,
                label,
            }) => {
                format!(
                    "Heading (L{}, id: {:?}, label: {:?}): {:?}",
                    level, id, label, body
                )
            }
            Block::Table(Table {
                columns,
                header_rows,
                rows: _,
                id,
                label,
            }) => {
                format!(
                    "Table (Columns: {}, id: {:?}, label: {:?}, Header rows: {})",
                    columns, id, label, header_rows
                ) // NOTE: TBD Improve the to string conversion
            }
            Block::Paragraph(body) => {
                format!("Paragraph {:?}", body)
            }
            Block::CodeBlock(CodeBlock { language, content }) => {
                let language: String = match language {
                    Some(string) => string.clone(),
                    None => String::from("Unkown"),
                };
                format!("CodeBlock (Language: {}): \n {:?}", language, content)
            }
            Block::List(List { ordered, items }) => {
                format!("List (ordered: {}): {:?}", ordered, items)
            }
            Block::FuncCall(FuncCall {
                name,
                args,
                bodies,
                id: _,
            }) => {
                let mut body_buffer = String::from("");

                if let Some(content_blocks) = bodies.as_ref() {
                    for block in content_blocks {
                        body_buffer += "Block \n";
                        for content in block {
                            body_buffer += &content.to_string();
                        }
                    }
                    format!("{} ({:?}): {:?}", name.0, args, body_buffer)
                } else {
                    String::from("<Body: Empty>")
                }
            }

            Block::BlockMath(math) => {
                // Math { content, id, label}
                assert!(
                    math.is_block,
                    "The math must be a block since it is in the block enum"
                );

                let label_string = match &math.label {
                    Some(string) => &string.0,
                    None => "No-label",
                };

                let id_string = match &math.id {
                    Some(value) => &value.0,
                    None => &String::new(),
                };

                format!(
                    "(id: {}, label: {}): {}",
                    id_string, label_string, math.content
                )
            }

            Block::Image(Image {
                src,
                caption,
                id,
                label,
                height,
            }) => {
                format!(
                    "Image (src: {:?}, caption: {:?}, id: {:?}, label: {:?}, height: {:?})",
                    src, caption, id, label, height
                )
            }

            Block::EnvCommon(e) => {
                let env_string = format!("ENV {:?}", e);
                match &e.t {
                    EnvType::Theorem(Theorem { kind }) => {
                        format!("Theorem {:?} {:?} {}", kind, e.title, env_string)
                    }

                    _ => {
                        format!("{} {:?} {}", e.t.type_name(), e.title, env_string)
                    }
                }
            }

            Block::Note(Note { body, title }) => {
                format!("Note {:?}: {:?}", title, body)
            }

            Block::Plot(p) => {
                format!(
                    "Plot (caption: {:?}, series count: {}, id: {:?}, label: {:?}, height: {:?})",
                    p.caption,
                    p.series.len(),
                    p.id,
                    p.label,
                    p.height
                )
            }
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
                buf.push_str(&format!("@{}", reference.label.0));
            }
            Inline::FuncCall(_func) => {
                // Handle or skip function calls as needed
            }

            Inline::Concept(con) => {
                buf.push_str(&con.name);
            }
        }
    }
}

/// Flattens a list of blocks down to their inline content, in document
/// order. Containers (List, FuncCall, Table) are recursed into; blocks with
/// no inline representation (CodeBlock, BlockMath, Image) are skipped.
pub fn blocks_to_inlines(blocks: &[Block]) -> Vec<Inline> {
    let mut out = Vec::new();
    for block in blocks {
        append_block_inlines(block, &mut out);
    }
    out
}

fn append_block_inlines(block: &Block, out: &mut Vec<Inline>) {
    match block {
        Block::Heading(h) => out.extend(h.body.iter().cloned()),
        Block::Paragraph(inlines) => out.extend(inlines.iter().cloned()),

        Block::List(list) => {
            for item in &list.items {
                out.extend(blocks_to_inlines(item));
            }
        }

        Block::Table(table) => {
            for row in &table.rows {
                for cell in row {
                    out.extend(blocks_to_inlines(cell));
                }
            }
        }

        Block::FuncCall(fc) => {
            if let Some(bodies) = &fc.bodies {
                for body in bodies {
                    out.extend(blocks_to_inlines(body));
                }
            }
        }

        Block::EnvCommon(e) => {
            out.extend(blocks_to_inlines(&e.body));
        }

        Block::Note(note) => {
            out.extend(blocks_to_inlines(&note.body));
        }

        // No inline content to contribute.
        Block::CodeBlock(_) | Block::BlockMath(_) | Block::Image(_) | Block::Plot(_) => {}
    }
}
