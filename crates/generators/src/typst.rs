//! Typst output target. LaTeX math is passed through to the mitex package.
//!
//! Standalone output is the preamble followed by the body. Body-only output
//! needs `TypstGen::preamble()` in the including file, or math and @refs fail.

use parser::ast;
use std::collections::{HashMap, HashSet};

const PREAMBLE: &str = r##"#import "@preview/mitex:0.2.5": mi, mitex

#set heading(numbering: "1.1")

#let env(it) = block(width: 100%, inset: (left: 1em), stroke: (left: 1pt), align(left, {
  strong({
    it.supplement
    [ ]
    it.counter.display(it.numbering)
    if it.caption != none [ (#it.caption.body)]
    [.]
  })
  parbreak()
  it.body
}))

#show figure.where(kind: "theorem"): set block(breakable: true)
#show figure.where(kind: "theorem"): env
#show figure.where(kind: "lemma"): set block(breakable: true)
#show figure.where(kind: "lemma"): env
#show figure.where(kind: "corollary"): set block(breakable: true)
#show figure.where(kind: "corollary"): env
#show figure.where(kind: "proposition"): set block(breakable: true)
#show figure.where(kind: "proposition"): env
#show figure.where(kind: "claim"): set block(breakable: true)
#show figure.where(kind: "claim"): env
#show figure.where(kind: "definition"): set block(breakable: true)
#show figure.where(kind: "definition"): env
#show figure.where(kind: "deep_dive"): set block(breakable: true)
#show figure.where(kind: "deep_dive"): env
#show figure.where(kind: "example"): set block(breakable: true)
#show figure.where(kind: "example"): env
#show figure.where(kind: "summary"): set block(breakable: true)
#show figure.where(kind: "summary"): env

#show figure.where(kind: "equation"): it => grid(
  columns: (1fr, auto),
  align: horizon,
  it.body,
  it.counter.display("(1)"),
)
"##;

#[derive(Clone)]
struct Target {
    label: String,
    /// None: Typst numbers it. Some: plain link with this text.
    text: Option<&'static str>,
    is_theorem: bool,
}

pub struct TypstGen {
    standalone: bool,
    merge_proofs: bool,
    /// keyed by both the node's id and its label
    targets: HashMap<String, Target>,
    /// theorem label -> proofs rendered inside it
    proofs: HashMap<String, Vec<ast::EnvCommon>>,
    /// Typst rejects refs to duplicated labels, so each is emitted once
    emitted: HashSet<String>,
}

impl Default for TypstGen {
    fn default() -> Self {
        Self::new()
    }
}

impl TypstGen {
    pub fn new() -> Self {
        Self {
            standalone: true,
            merge_proofs: false,
            targets: HashMap::new(),
            proofs: HashMap::new(),
            emitted: HashSet::new(),
        }
    }

    pub fn with_standalone(mut self, standalone: bool) -> Self {
        self.standalone = standalone;
        self
    }

    pub fn with_merged_proofs(mut self, merge: bool) -> Self {
        self.merge_proofs = merge;
        self
    }

    pub fn preamble() -> &'static str {
        PREAMBLE
    }

    pub fn generate(&mut self, doc: &parser::registry::ResolvedDocument) -> String {
        self.targets.clear();
        self.proofs.clear();
        self.emitted.clear();

        self.index_targets(&doc.body);
        if self.merge_proofs {
            self.index_proofs(&doc.body);
        }

        let body = self.blocks(&doc.body);
        if self.standalone {
            let outline = if parser::outline::build_outline(&doc.body).is_empty() {
                ""
            } else {
                "#outline()\n\n"
            };
            format!("{PREAMBLE}\n{outline}{body}\n")
        } else {
            format!("{body}\n")
        }
    }

    // ── Indexing ─────────────────────────────────────────────────────────────

    fn add_target(
        &mut self,
        id: &Option<ast::NodeId>,
        label: &Option<ast::NodeId>,
        text: Option<&'static str>,
        is_theorem: bool,
    ) {
        let Some(name) = label_name(id, label) else {
            return;
        };
        let target = Target {
            label: name,
            text,
            is_theorem,
        };
        for key in [id, label].into_iter().flatten() {
            self.targets.insert(key.0.clone(), target.clone());
        }
    }

    fn index_targets(&mut self, blocks: &[ast::Block]) {
        for block in blocks {
            match block {
                ast::Block::Heading(h) => self.add_target(&h.id, &h.label, None, false),
                ast::Block::BlockMath(m) => self.add_target(&m.id, &m.label, None, false),
                ast::Block::Image(i) => self.add_target(&i.id, &i.label, None, false),
                ast::Block::Plot(p) => self.add_target(&p.id, &p.label, None, false),
                ast::Block::Table(t) => self.add_target(&t.id, &t.label, None, false),
                ast::Block::EnvCommon(e) => {
                    let is_theorem = matches!(e.t, ast::EnvType::Theorem(_));
                    let text = matches!(e.t, ast::EnvType::Proof(_)).then_some("Proof");
                    self.add_target(&e.id, &e.label, text, is_theorem);
                }
                _ => {}
            }
            for children in child_blocks(block) {
                self.index_targets(children);
            }
        }
    }

    fn index_proofs(&mut self, blocks: &[ast::Block]) {
        for block in blocks {
            if let ast::Block::EnvCommon(e) = block {
                if let Some(theorem) = self.merge_target(e) {
                    self.proofs.entry(theorem).or_default().push(e.clone());
                }
            }
            for children in child_blocks(block) {
                self.index_proofs(children);
            }
        }
    }

    fn lookup(&self, r: &ast::Ref) -> Option<&Target> {
        let resolved = r.resolved.as_ref()?;
        self.targets
            .get(&resolved.0)
            .or_else(|| self.targets.get(&r.label.0))
    }

    /// The label of the theorem this block should be moved into, if any.
    fn merge_target(&self, e: &ast::EnvCommon) -> Option<String> {
        let ast::EnvType::Proof(ast::Proof { of: Some(r) }) = &e.t else {
            return None;
        };
        self.lookup(r)
            .filter(|t| t.is_theorem)
            .map(|t| t.label.clone())
    }

    /// ` <label>` to put after an element, or nothing.
    fn anchor(&mut self, id: &Option<ast::NodeId>, label: &Option<ast::NodeId>) -> String {
        match label_name(id, label) {
            Some(name) if self.emitted.insert(name.clone()) => format!(" <{name}>"),
            _ => String::new(),
        }
    }

    // ── Blocks ───────────────────────────────────────────────────────────────

    fn blocks(&mut self, blocks: &[ast::Block]) -> String {
        blocks
            .iter()
            .map(|b| self.block(b))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// Blocks as a `[...]` content argument.
    fn content(&mut self, blocks: &[ast::Block]) -> String {
        format!("[\n{}\n]", self.blocks(blocks))
    }

    fn block(&mut self, block: &ast::Block) -> String {
        match block {
            ast::Block::Heading(h) => {
                let body = self.inlines(&h.body);
                let anchor = self.anchor(&h.id, &h.label);
                format!("#heading(level: {})[{body}]{anchor}", h.level.max(1))
            }
            ast::Block::Paragraph(inlines) => self.inlines(inlines),
            ast::Block::CodeBlock(cb) => {
                let lang = match &cb.language {
                    Some(l) => format!(", lang: {}", string(l)),
                    None => String::new(),
                };
                format!("#raw({}, block: true{lang})", string(&cb.content))
            }
            ast::Block::List(l) => {
                let func = if l.ordered { "enum" } else { "list" };
                let items: String = l
                    .items
                    .iter()
                    .map(|item| format!("{},\n", self.content(item)))
                    .collect();
                format!("#{func}(\n{items})")
            }
            ast::Block::Table(t) => self.table(t),
            ast::Block::FuncCall(fc) => {
                // No fixed semantics: keep the bodies, drop the call.
                let bodies = fc.bodies.iter().flatten();
                bodies
                    .map(|b| self.blocks(b))
                    .collect::<Vec<_>>()
                    .join("\n\n")
            }
            ast::Block::BlockMath(m) => {
                let math = format!("mitex({})", string(&m.content));
                let anchor = self.anchor(&m.id, &m.label);
                if anchor.is_empty() {
                    format!("#{math}")
                } else {
                    format!(
                        "#figure({math}, kind: \"equation\", supplement: [Equation], numbering: \"1\"){anchor}"
                    )
                }
            }
            ast::Block::Image(img) => self.image(img),
            ast::Block::EnvCommon(e) => {
                if self.merge_proofs && self.merge_target(e).is_some() {
                    String::new() // rendered inside its theorem
                } else {
                    self.env(e, true)
                }
            }
            ast::Block::Note(n) => {
                let title = match &n.title {
                    Some(t) => format!("Note ({t})"),
                    None => "Note".to_string(),
                };
                format!(
                    "#block(width: 100%, inset: 8pt, stroke: 0.5pt)[\n#strong({})\n\n{}\n]",
                    string(&format!("{title}.")),
                    self.blocks(&n.body)
                )
            }
            ast::Block::Plot(p) => {
                let caption = match &p.caption {
                    Some(c) => format!(", caption: [{}]", escape(c)),
                    None => String::new(),
                };
                let height = p.height.unwrap_or(360) as f64 * 0.75;
                let anchor = self.anchor(&p.id, &p.label);
                format!(
                    "#figure(rect(width: 100%, height: {height}pt, align(center + horizon)[Plot placeholder]), kind: \"plot\", supplement: [Plot]{caption}){anchor}"
                )
            }
        }
    }

    fn table(&mut self, t: &ast::Table) -> String {
        let cells: Vec<String> = t
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|c| format!("{}, ", self.content(c)))
                    .collect()
            })
            .collect();
        let split = t.header_rows.min(cells.len());
        let header = if split > 0 {
            format!("table.header({}),\n", cells[..split].concat())
        } else {
            String::new()
        };
        let table = format!(
            "table(columns: {},\n{header}{})",
            t.columns.max(1),
            cells[split..].join("\n")
        );
        let anchor = self.anchor(&t.id, &t.label);
        if anchor.is_empty() {
            format!("#{table}")
        } else {
            format!("#figure({table}, kind: table){anchor}")
        }
    }

    fn image(&mut self, img: &ast::Image) -> String {
        // Typst cannot load remote or data: sources.
        let remote = ["http://", "https://", "data:"]
            .iter()
            .any(|p| img.src.starts_with(p));
        let element = if remote {
            format!("link({})[Image]", string(&img.src))
        } else {
            // NOTE: There needs to be better handling of heights across different formats
            let height = match img.height {
                Some(h) => format!(", height: {}pt", h as f64 * 0.5),
                None => String::new(),
            };
            format!("image({} {height}, fit: \"contain\")", string(&img.src))
        };

        let anchor = self.anchor(&img.id, &img.label);
        if img.caption.is_none() && anchor.is_empty() {
            return format!("#{element}");
        }
        let caption = match &img.caption {
            Some(c) => format!(", caption: [{}]", escape(c)),
            None => String::new(),
        };
        format!("#figure({element}, kind: image, supplement: [Figure]{caption}){anchor}")
    }

    fn env(&mut self, e: &ast::EnvCommon, show_of: bool) -> String {
        let title = e.title.as_ref().map(|t| self.inlines(t));
        let anchor = self.anchor(&e.id, &e.label);
        let mut body = self.blocks(&e.body);

        if let ast::EnvType::Proof(p) = &e.t {
            let mut heading = String::from("#emph[Proof]");
            if let (Some(r), true) = (&p.of, show_of) {
                heading.push_str(&format!(" of {}", self.reference(r)));
            }
            if let Some(t) = title {
                heading.push_str(&format!(" \\({t})"));
            }
            return format!(
                "#block(width: 100%)[\n{heading}\\.\n\n{body}\n#h(1fr) $square$\n]{anchor}"
            );
        }

        let (kind, name) = match &e.t {
            ast::EnvType::Theorem(th) => (
                th.kind.display_name().to_lowercase(),
                th.kind.display_name(),
            ),
            other => (other.type_name().to_string(), other.display_name()),
        };

        if let Some(label) = label_name(&e.id, &e.label) {
            if let Some(proofs) = self.proofs.get(&label).cloned() {
                for proof in &proofs {
                    let rendered = self.env(proof, false);
                    body.push_str("\n\n");
                    body.push_str(&rendered);
                }
            }
        }

        let caption = match title {
            Some(t) => format!(", caption: [{t}]"),
            None => String::new(),
        };
        format!(
            "#figure(kind: \"{kind}\", supplement: [{name}], numbering: \"1\"{caption})[\n{body}\n]{anchor}"
        )
    }

    // ── Inlines ──────────────────────────────────────────────────────────────

    fn inlines(&mut self, inlines: &[ast::Inline]) -> String {
        inlines.iter().map(|i| self.inline(i)).collect()
    }

    fn inline(&mut self, inline: &ast::Inline) -> String {
        match inline {
            ast::Inline::Text(s) => escape(s),
            ast::Inline::Bold(inner) => format!("#strong[{}]", self.inlines(inner)),
            ast::Inline::Italic(inner) => format!("#emph[{}]", self.inlines(inner)),
            ast::Inline::Code(s) => format!("#raw({})", string(s)),
            ast::Inline::InlineMath(s) => format!("#mi({})", string(s)),
            ast::Inline::Ref(r) => self.reference(r),
            ast::Inline::Concept(c) => format!("#emph[{}]", escape(&c.name)),
            ast::Inline::FuncCall(fc) => {
                let blocks: Vec<ast::Block> =
                    fc.bodies.iter().flatten().flatten().cloned().collect();
                self.inlines(&ast::blocks_to_inlines(&blocks))
            }
        }
    }

    fn reference(&self, r: &ast::Ref) -> String {
        match self.lookup(r) {
            Some(Target {
                label, text: None, ..
            }) => {
                format!("#ref(label({}))", string(label))
            }
            Some(Target {
                label,
                text: Some(text),
                ..
            }) => format!("#link(label({}))[{text}]", string(label)),
            // dangling, or a target that cannot be linked
            None => format!("#raw({})", string(&format!("@{}", r.label.0))),
        }
    }
}

// ── Helpers ──────────────────────────────────────────────────────────────────

fn child_blocks(block: &ast::Block) -> Vec<&[ast::Block]> {
    match block {
        ast::Block::EnvCommon(e) => vec![e.body.as_slice()],
        ast::Block::Note(n) => vec![n.body.as_slice()],
        ast::Block::List(l) => l.items.iter().map(Vec::as_slice).collect(),
        ast::Block::Table(t) => t.rows.iter().flatten().map(Vec::as_slice).collect(),
        ast::Block::FuncCall(fc) => fc.bodies.iter().flatten().map(Vec::as_slice).collect(),
        _ => Vec::new(),
    }
}

/// The Typst label for a node, preferring the author's label over the id.
fn label_name(id: &Option<ast::NodeId>, label: &Option<ast::NodeId>) -> Option<String> {
    let raw = label.as_ref().or(id.as_ref())?;
    Some(
        raw.0
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || "_-.:".contains(c) {
                    c
                } else {
                    '-'
                }
            })
            .collect(),
    )
}

/// Escapes text for Typst markup.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\#$*_`<>@[]()~/=-+.".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A quoted Typst string literal.
fn string(s: &str) -> String {
    let escaped = s
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t");
    format!("\"{escaped}\"")
}
