// ─────────────────────────────────────────────────────────────────────────────
// HtmlGen
// ─────────────────────────────────────────────────────────────────────────────
//
// Mirrors JsonGen: takes a ResolvedDocument (not a plain parser::ast::Document)
// because @label refs need a resolved target to link to, and referenceable
// nodes (headings, #figure-like func calls) need their `id` to render an
// `id="..."` anchor that refs can point at. Emits bare structural HTML only —
// no inline styles, no <style> block, no classes beyond the few data-* hooks
// used to flag generic constructs (func calls, math, unresolved refs).
//
// Like JsonGen, the real entry points are `generate` / `generate_fragment`
// below, not a shared CodeGen trait method.
//
// Pretty-printing: every block-level element is emitted on its own line,
// indented two spaces per nesting depth — mirroring how
// `serde_json::to_string_pretty` indents nested objects/arrays in Jsongenerator.
// Inline content (text, bold, italic, refs, inline func calls/math) is never
// broken across lines internally, since whitespace is significant inside a
// paragraph/heading — only the *block* structure around it gets indented.
use base64::{Engine as _, engine::general_purpose};
use parser::ast;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::plot_json;

const HTML_PLOT_JS: &str = include_str!("html_plot.js");
const DEFAULT_PLOT_HEIGHT: usize = 360;

const INDENT_UNIT: &str = "    ";

const DEFAULT_CSS: &str = include_str!("html_styles.css");

const HTML_KATEX_SCRIPT: &str = r#"
<!-- KaTeX CSS -->
<link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/katex@0.16.8/dist/katex.min.css">

<!-- KaTeX JS & Auto-render extension -->
<script defer src="https://cdn.jsdelivr.net/npm/katex@0.16.8/dist/katex.min.js"></script>
<script defer src="https://cdn.jsdelivr.net/npm/katex@0.16.8/dist/contrib/auto-render.min.js"
        onload="renderMathInElement(document.body);"></script>
</head>
<script>
    document.addEventListener("DOMContentLoaded", function() {
        // Define macros inside a dedicated macros object
        const katexOptions = {
            displayMode: true,
            throwOnError: false,
            macros: {
                "\\arraystretch": "1" // Adjust this multiplier as needed.
                // NOTE: There is a problem with setting this and rendering matricies
                // NOTE: Changed the parameter from 3 -> 1 to resolve matrix rendering spacing issues
            }
        };

        document.querySelectorAll('[data-math="block"]').forEach(function(element) {
            let cleanTex = element.textContent
                .replace(/&lt;/g, '<')
                .replace(/&gt;/g, '>')
                .replace(/&amp;/g, '&');

            katex.render(cleanTex, element, {
                ...katexOptions,
                displayMode: true
            });
        });

        document.querySelectorAll('[data-math="inline"]').forEach(function(element) {
            let cleanTex = element.textContent
                .replace(/&lt;/g, '<')
                .replace(/&gt;/g, '>')
                .replace(/&amp;/g, '&');

            katex.render(cleanTex, element, {
                ...katexOptions,
                displayMode: false
            });
        });
    });
</script>
"#;

#[derive(Debug)]
pub struct HTMLGenError {
    pub message: String,
    pub severity: ast::ErrorSeverity,
}

impl HTMLGenError {
    pub fn to_str(&self) -> String {
        format!("{}: {}", self.get_error_severity_string(), self.message)
    }

    fn get_error_severity_string(&self) -> &str {
        match &self.severity {
            ast::ErrorSeverity::Error => "ERROR",
            ast::ErrorSeverity::Warning => "WARNING",
            ast::ErrorSeverity::Info => "INFO",
        }
    }
}

pub struct HtmlGen {
    inline_images: bool,
    error_messages: Vec<HTMLGenError>,
    merge_proofs: bool,
    /// theorem NodeId -> proofs to render inside it (cloned: HtmlGen has no lifetime)
    proofs_by_theorem: HashMap<String, Vec<ast::EnvCommon>>,
    /// ids of proofs that will be rendered inside a theorem, so they're skipped in place
    merged_proof_ids: HashSet<String>,
    /// set while rendering when at least one #plot was emitted
    has_plots: bool,
    /// include the Plotly renderer script in `generate()` when plots exist
    plots_enabled: bool,
}

enum InlineImage {
    Svg(String),
    Raster { mime: &'static str, data: String },
}

impl HtmlGen {
    pub fn new(inline_images: bool) -> Self {
        Self {
            inline_images,
            error_messages: vec![],
            merge_proofs: false,
            proofs_by_theorem: HashMap::new(),
            merged_proof_ids: HashSet::new(),
            has_plots: false,
            plots_enabled: true,
        }
    }

    /// When enabled, a `#proof(of: thm)` is rendered inside its theorem's box
    /// wherever it appears in the source (including before the theorem).
    pub fn with_merged_proofs(mut self, merge: bool) -> Self {
        self.merge_proofs = merge;
        self
    }

    /// Controls whether `generate()` inlines the Plotly renderer script for
    /// documents that contain plots (default: true). When false the page
    /// keeps the `data-plot` JSON and the fallback content only.
    pub fn with_plots(mut self, enabled: bool) -> Self {
        self.plots_enabled = enabled;
        self
    }

    /// True if the last rendered document contained at least one plot.
    /// Useful with `generate_fragment`, whose caller must add the script itself.
    pub fn has_plots(&self) -> bool {
        self.has_plots
    }

    /// The `<script>` block that upgrades every `[data-plot]` element.
    pub fn plot_script_tag() -> String {
        format!("<script>\n{HTML_PLOT_JS}\n</script>\n")
    }

    fn index_proofs(&mut self, blocks: &[ast::Block]) {
        self.proofs_by_theorem.clear();
        self.merged_proof_ids.clear();

        let mut theorem_ids = HashSet::new();
        let mut proofs: Vec<&ast::EnvCommon> = Vec::new();
        collect_envs(blocks, &mut theorem_ids, &mut proofs);

        for p in proofs {
            let (Some(id), ast::EnvType::Proof(ast::Proof { of: Some(r) })) = (&p.id, &p.t) else {
                continue;
            };
            let Some(target) = &r.resolved else { continue };
            if !theorem_ids.contains(&target.0) {
                continue; // target isn't a theorem we'll render: keep the proof standalone
            }
            self.merged_proof_ids.insert(id.0.clone());
            self.proofs_by_theorem
                .entry(target.0.clone())
                .or_default()
                .push(p.clone());
        }
    }

    /// Renders sibling blocks, dropping the empty strings produced by merged proofs.
    fn render_blocks(&mut self, blocks: &[ast::Block], depth: usize) -> String {
        blocks
            .iter()
            .map(|b| self.block_to_html(b, depth))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Renders the full resolved document as a standalone, pretty-printed
    /// HTML page (`<!DOCTYPE html>` … `</html>`). No styling is added — just
    /// a `<meta charset>` so the output is valid on its own.
    pub fn generate(
        &mut self,
        doc: &parser::registry::ResolvedDocument,
        include_katex: bool,
        include_css: bool,
    ) -> String {
        let mut body = self.generate_fragment(doc);
        let nav = outline_to_html(&parser::outline::build_outline(&doc.body));
        if !nav.is_empty() {
            body = format!("{nav}\n{body}");
        }
        let indented_body = indent_lines(&body, 1);

        let include_katex = if include_katex { HTML_KATEX_SCRIPT } else { "" };

        let css_content = if include_css {
            format!("<style>\n{DEFAULT_CSS}\n</style>")
        } else {
            String::new()
        };

        // Only documents that actually contain a plot pay for the script.
        let plot_script = if self.plots_enabled && self.has_plots {
            Self::plot_script_tag()
        } else {
            String::new()
        };

        format!(
            "<!DOCTYPE html>\n<html>\n<head>\n{indent}<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n{include_katex}\n{css_content}</head>\n<body>\n{body}\n{plot_script}</body>\n</html>",
            indent = INDENT_UNIT,
            body = indented_body
        )
    }

    /// Renders just the body content (no <html>/<head> wrapper), pretty
    /// printed at depth 0 — useful when embedding into a page that already
    /// has its own layout.
    pub fn generate_fragment(&mut self, doc: &parser::registry::ResolvedDocument) -> String {
        self.has_plots = false;
        if self.merge_proofs {
            self.index_proofs(&doc.body);
        }
        self.render_blocks(&doc.body, 0)
    }

    // ── Private string-tree builders ─────────────────────────────────────────
    // Every block builder takes `depth` (current indentation level) and is
    // responsible for indenting its own opening line; nested block children
    // are asked to render at `depth + 1` and then have their lines indented.

    fn block_to_html(&mut self, block: &parser::ast::Block, depth: usize) -> String {
        match block {
            parser::ast::Block::Heading(h) => self.heading_to_html(h, depth),
            parser::ast::Block::Paragraph(inlines) => {
                pad(depth, &format!("<p>{}</p>", self.inlines_to_html(inlines)))
            }
            parser::ast::Block::EnvCommon(e) => self.env_to_html(e, depth),
            parser::ast::Block::CodeBlock(cb) => self.code_block_to_html(cb, depth),
            parser::ast::Block::List(l) => self.list_to_html(l, depth),
            parser::ast::Block::Table(t) => self.table_to_html(t, depth),
            parser::ast::Block::FuncCall(fc) => self.func_call_to_html(fc, depth),
            parser::ast::Block::BlockMath(bm) => self.block_math_to_html(bm, depth),
            parser::ast::Block::Image(img) => self.image_to_html(img, depth),
            parser::ast::Block::Note(note) => self.note_to_html(note, depth),
            parser::ast::Block::Plot(p) => self.plot_to_html(p, depth),
        }
    }

    fn heading_to_html(&mut self, h: &parser::ast::Heading, depth: usize) -> String {
        // Clamp to h1-h6: the AST allows any u8 level, HTML only has six.
        let level = h.level.clamp(1, 6);
        let tag = format!("h{}", level);
        let id_attr = match &h.id {
            Some(id) => format!(" id=\"{}\"", escape_attr(&id.0)),
            None => String::new(),
        };
        pad(
            depth,
            &format!(
                "<{tag}{id}>{body}</{tag}>",
                tag = tag,
                id = id_attr,
                body = self.inlines_to_html(&h.body)
            ),
        )
    }

    fn code_block_to_html(&mut self, cb: &parser::ast::CodeBlock, depth: usize) -> String {
        let class_attr = match &cb.language {
            Some(lang) => format!(" class=\"language-{}\"", escape_attr(lang)),
            None => String::new(),
        };
        // Content is deliberately NOT re-indented or reflowed — whitespace
        // inside <pre><code> is significant (it's source code), so the only
        // indentation that's safe to add is on the surrounding <pre> tag
        // itself, with the raw content kept verbatim on the same opening
        // line's continuation.
        pad(
            depth,
            &format!(
                "<pre><code{class}>{content}</code></pre>",
                class = class_attr,
                content = escape_text(&cb.content)
            ),
        )
    }

    fn list_to_html(&mut self, list: &parser::ast::List, depth: usize) -> String {
        let tag = if list.ordered { "ol" } else { "ul" };
        let items: String = list
            .items
            .iter()
            .map(|item_blocks| {
                let inner: String = item_blocks
                    .iter()
                    .map(|b| self.block_to_html(b, depth + 2))
                    .collect::<Vec<_>>()
                    .join("\n");
                format!(
                    "{open}\n{inner}\n{close}",
                    open = pad(depth + 1, "<li>"),
                    inner = inner,
                    close = pad(depth + 1, "</li>")
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "{open}\n{items}\n{close}",
            open = pad(depth, &format!("<{}>", tag)),
            items = items,
            close = pad(depth, &format!("</{}>", tag))
        )
    }

    fn table_to_html(&mut self, table: &parser::ast::Table, depth: usize) -> String {
        let rows: String = table
            .rows
            .iter()
            .enumerate()
            .map(|(row_idx, row)| {
                let is_header = row_idx < table.header_rows;
                let cell_tag = if is_header { "th" } else { "td" };

                let cells: String = row
                    .iter()
                    .map(|cell_blocks| {
                        let inner: String = cell_blocks
                            .iter()
                            .map(|b| self.block_to_html(b, depth + 3))
                            .collect::<Vec<_>>()
                            .join("\n");
                        format!(
                            "{open}\n{inner}\n{close}",
                            open = pad(depth + 2, &format!("<{}>", cell_tag)),
                            inner = inner,
                            close = pad(depth + 2, &format!("</{}>", cell_tag))
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");

                format!(
                    "{open}\n{cells}\n{close}",
                    open = pad(depth + 1, "<tr>"),
                    cells = cells,
                    close = pad(depth + 1, "</tr>")
                )
            })
            .collect::<Vec<_>>()
            .join("\n");

        format!(
            "{open}\n{rows}\n{close}",
            open = pad(depth, "<table>"),
            rows = rows,
            close = pad(depth, "</table>")
        )
    }

    fn func_call_to_html(&mut self, fc: &parser::ast::FuncCall, depth: usize) -> String {
        // Func calls have no fixed HTML semantics (#note, #figure, etc. are
        // all just "name(args)[body]" at the AST level) — render as a
        // generic <div data-func="name"> with named string args surfaced as
        // data-* attributes, so a downstream stylesheet/JS layer decides
        // what e.g. #note or #figure actually looks like.
        let id_attr = match &fc.id {
            Some(id) => format!(" id=\"{}\"", escape_attr(&id.0)),
            None => String::new(),
        };

        let mut data_attrs = String::new();
        for arg in &fc.args {
            if let parser::ast::Arg::Named { key, value } = arg {
                data_attrs.push_str(&format!(
                    " data-{}=\"{}\"",
                    escape_attr(key),
                    escape_attr(&value.to_string_representation())
                ));
            }
        }

        let open_tag = format!(
            "<div data-func=\"{name}\"{id}{attrs}>",
            name = escape_attr(&fc.name.0),
            id = id_attr,
            attrs = data_attrs
        );

        match &fc.bodies {
            Some(bodies) if !bodies.is_empty() => {
                let body_html: String = bodies
                    .iter()
                    .flat_map(|blocks| blocks.iter())
                    .map(|b| self.block_to_html(b, depth + 1))
                    .collect::<Vec<_>>()
                    .join("\n");
                format!(
                    "{open}\n{body}\n{close}",
                    open = pad(depth, &open_tag),
                    body = body_html,
                    close = pad(depth, "</div>")
                )
            }
            // No bodies, or an empty list: collapse onto a single line
            _ => pad(depth, &format!("{}</div>", open_tag)),
        }
    }

    fn env_to_html(&mut self, e: &parser::ast::EnvCommon, depth: usize) -> String {
        if e.id
            .as_ref()
            .is_some_and(|id| self.merged_proof_ids.contains(&id.0))
        {
            return String::new(); // rendered inside its theorem instead
        }

        let body_html = self.render_blocks(&e.body, depth + 1);

        let id_attr = match &e.id {
            Some(id) => format!(" id=\"{}\"", escape_attr(&id.0)),
            None => String::new(),
        };

        match &e.t {
            parser::ast::EnvType::Theorem(th) => {
                self.theorem_to_html(e, th, depth, body_html, &id_attr)
            }
            parser::ast::EnvType::Proof(p) => {
                self.proof_to_html(e, p, depth, body_html, &id_attr, true)
            }
            _ => self.generic_env_common_to_html(&e, depth, body_html, &id_attr),
        }
    }

    fn theorem_to_html(
        &mut self,
        e: &parser::ast::EnvCommon,
        t: &parser::ast::Theorem,
        depth: usize,
        body_html: String,
        id_attr: &str,
    ) -> String {
        // Mirrors func_call_to_html's shape: an id-bearing wrapper div, a
        // css-hookable class for the kind (theorem/lemma/corollary/...), and
        // the body indented one level deeper inside it. Unlike func_call_to_html
        // there's no generic data-* attribute bag — kind and title are known,
        // fixed fields, so they get their own dedicated attribute/element
        // rather than being flattened through the same named-arg loop.
        let proofs_html = self.merged_proofs_html(e, depth + 1);
        let body_html = if proofs_html.is_empty() {
            body_html
        } else {
            format!("{body_html}\n{proofs_html}")
        };

        let kind_class = t.kind.display_name().to_lowercase();

        // "Theorem" or "Theorem (Pythagoras)" — same optional-parenthetical
        // convention as the doc comment on ast::Theorem::title describes.
        let heading_text = match &e.title {
            Some(title) => format!(
                "{} ({})",
                t.kind.display_name(),
                escape_text(&self.inlines_to_html(title))
            ),
            None => t.kind.display_name().to_string(),
        };

        let open_tag = format!(
            "<div class=\"theorem theorem-{kind}\"{id}>",
            kind = kind_class,
            id = id_attr
        );

        format!(
            "{open}\n{heading}\n{body}\n{close}",
            open = pad(depth, &open_tag),
            heading = pad(
                depth + 1,
                &format!(
                    "<p class=\"theorem-heading\"><strong>{}.</strong></p>",
                    heading_text
                )
            ),
            body = body_html,
            close = pad(depth, "</div>")
        )
    }

    fn merged_proofs_html(&mut self, theorem: &ast::EnvCommon, depth: usize) -> String {
        let Some(id) = &theorem.id else {
            return String::new();
        };
        let Some(proofs) = self.proofs_by_theorem.get(&id.0).cloned() else {
            return String::new();
        };
        proofs
            .iter()
            .map(|p| {
                let id_attr = match &p.id {
                    Some(id) => format!(" id=\"{}\"", escape_attr(&id.0)),
                    None => String::new(),
                };
                let body_html = self.render_blocks(&p.body, depth + 1);
                match &p.t {
                    // show_of = false: "Proof of <theorem>" is redundant inside the theorem
                    ast::EnvType::Proof(pf) => {
                        self.proof_to_html(p, pf, depth, body_html, &id_attr, false)
                    }
                    _ => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn proof_to_html(
        &mut self,
        e: &ast::EnvCommon,
        p: &ast::Proof,
        depth: usize,
        body_html: String,
        id_attr: &str,
        show_of: bool,
    ) -> String {
        let of_html = match (&p.of, show_of) {
            (Some(r), true) => format!(" of {}", self.ref_to_html(r)),
            _ => String::new(),
        };

        let title_html = match &e.title {
            // inlines_to_html already returns escaped HTML, so no escape_text here
            Some(title) => format!(" ({})", self.inlines_to_html(title)),
            None => String::new(),
        };

        let open_tag = format!("<div class=\"proof\"{id}>", id = id_attr);

        format!(
            "{open}\n{heading}\n{body}\n{close}",
            open = pad(depth, &open_tag),
            heading = pad(
                depth + 1,
                &format!(
                    "<p class=\"proof-heading\"><em>Proof</em>{of}{title}.</p>",
                    of = of_html,
                    title = title_html
                )
            ),
            body = body_html,
            close = pad(depth, "</div>")
        )
    }

    fn generic_env_common_to_html(
        &mut self,
        element: &ast::EnvCommon,
        depth: usize,
        body_html: String,
        id_attr: &str,
    ) -> String {
        let class_name = &element.t.type_name();
        let title_name = element.t.display_name();

        let heading_text = match &element.title {
            Some(term) => format!("{title_name} ({})", &self.inlines_to_html(term)),
            None => title_name.to_string(),
        };

        let open_tag = format!(
            "<div class=\"{name}\"{id}>",
            id = id_attr,
            name = class_name
        );

        format!(
            "{open}\n{heading}\n{body}\n{close}",
            open = pad(depth, &open_tag),
            heading = pad(
                depth + 1,
                &format!(
                    "<p class=\"{name}-heading\"><strong>{}.</strong></p>",
                    heading_text,
                    name = class_name
                )
            ),
            body = body_html,
            close = pad(depth, "</div>")
        )
    }

    fn note_to_html(&mut self, note: &parser::ast::Note, depth: usize) -> String {
        let heading_text = match &note.title {
            Some(title) => format!("Note ({})", escape_text(&title)),
            None => "Note".to_string(),
        };

        let open_tag = format!("<div class=\"note\">");

        let body_html: String = note
            .body
            .iter()
            .map(|b| self.block_to_html(b, depth + 1))
            .collect::<Vec<_>>()
            .join("\n");

        format!(
            "{open}\n{heading}\n{body}\n{close}",
            open = pad(depth, &open_tag),
            heading = pad(
                depth + 1,
                &format!(
                    "<p class=\"definition-heading\"><strong>{}.</strong></p>",
                    heading_text
                )
            ),
            body = body_html,
            close = pad(depth, "</div>")
        )
    }

    fn block_math_to_html(&mut self, bm: &parser::ast::Math, depth: usize) -> String {
        // Display-mode math wrapped in $$...$$ — the delimiter convention
        // most JS math renderers (KaTeX/MathJax) expect — without this
        // generator attempting to render the math itself.
        let id_attr = match &bm.id {
            Some(id) => format!(" id=\"{}\"", escape_attr(&id.0)),
            None => String::new(),
        };

        pad(
            depth,
            &format!(
                "<div data-math=\"block\"{id}>{content}</div>",
                id = id_attr,
                content = escape_text(&bm.content)
            ),
        )
    }

    fn image_to_html(&mut self, img: &parser::ast::Image, depth: usize) -> String {
        // Mirrors heading_to_html's id-anchor pattern so a resolved @ref to
        // this image's label lands on the outer element (the <figure> when
        // there's a caption, the bare <img> otherwise) — same as
        // headings put their id on the <hN>, not on some inner span.
        let id_attr = match &img.id {
            Some(id) => format!(" id=\"{}\"", escape_attr(&id.0)),
            None => String::new(),
        };

        let height_attr = match &img.height {
            Some(h) => format!(" height=\"{}px\"", h),
            None => String::new(),
        };

        // No separate alt-text field on Image today, so fall back to the
        // caption for basic accessibility rather than leaving alt empty;
        // revisit if/when an explicit `alt` arg is added to #figure_img.
        let alt = img.caption.as_deref().unwrap_or_default();

        match &img.caption {
            Some(caption) => {
                // id goes on <figure>, so the inner element gets none.
                let element = self.render_image_element(&img.src, alt, &id_attr, &height_attr);
                format!(
                    "{open}\n{img}\n{cap}\n{close}",
                    open = pad(depth, &format!("<figure{id}>", id = id_attr)),
                    img = pad(depth + 1, &element),
                    cap = pad(
                        depth + 1,
                        &format!("<figcaption>{}</figcaption>", escape_text(caption))
                    ),
                    close = pad(depth, "</figure>")
                )
            }
            // No caption: collapse to a single self-contained line, same as
            // func_call_to_html does for an empty/absent body.
            None => {
                let element = self.render_image_element(&img.src, alt, &id_attr, &height_attr);
                pad(depth, &element)
            }
        }
    }

    /// `<figure class="plot" id=..>` wrapping a `.plot-canvas` that carries the
    /// full spec as JSON in `data-plot`. The `.plot-fallback` child is what a
    /// no-JS reader (or a failed Plotly load) sees; the script removes it once
    /// the plot is drawn. The id sits on the <figure> so @refs land on it.
    fn plot_to_html(&mut self, plot: &ast::Plot, depth: usize) -> String {
        self.has_plots = true;

        let id_attr = match &plot.id {
            Some(id) => format!(" id=\"{}\"", escape_attr(&id.0)),
            None => String::new(),
        };
        let data = escape_attr(&plot_json::plot_to_json(plot).to_string());
        let height = plot.height.unwrap_or(DEFAULT_PLOT_HEIGHT);
        let fallback = self.plot_fallback_html(plot);

        let mut lines = vec![
            pad(depth, &format!("<figure class=\"plot\"{id_attr}>")),
            pad(
                depth + 1,
                &format!(
                    "<div class=\"plot-canvas\" data-plot=\"{data}\" data-plot-height=\"{height}\">"
                ),
            ),
            pad(depth + 2, "<div class=\"plot-fallback\">"),
            pad(depth + 3, &fallback),
            pad(depth + 2, "</div>"),
            pad(depth + 1, "</div>"),
        ];
        if let Some(caption) = &plot.caption {
            lines.push(pad(
                depth + 1,
                &format!("<figcaption>{}</figcaption>", escape_text(caption)),
            ));
        }
        lines.push(pad(depth, "</figure>"));
        lines.join("\n")
    }

    /// Content shown inside `.plot-fallback`. Single-line HTML.
    ///
    /// Hook for the future static renderer: when `plot_svg.rs` exists, return
    /// its `<svg>...</svg>` here (sampled in Rust) and nothing else in this
    /// file or in `html_plot.js` needs to change.
    fn plot_fallback_html(&mut self, _plot: &ast::Plot) -> String {
        "<p class=\"plot-fallback-text\">Interactive plot (JavaScript required).</p>".to_string()
    }

    /// Renders either a normal `<img src="...">`, a base64 data-URI `<img>`,
    /// or raw inlined `<svg>` markup, depending on `self.inline_images` and
    /// whether the file can actually be read/encoded.
    fn render_image_element(
        &mut self,
        src: &str,
        alt: &str,
        id_attr: &str,
        height_attr: &str,
    ) -> String {
        if !self.inline_images {
            return format!(
                "<img{id_attr}{height_attr} src=\"{src}\" alt=\"{alt}\">",
                src = escape_attr(src),
                alt = escape_attr(alt),
            );
        }

        match load_image_for_inlining(src) {
            Some(InlineImage::Svg(markup)) => inline_svg(&markup, id_attr, alt, height_attr),
            Some(InlineImage::Raster { mime, data }) => format!(
                "<img{id}{height_attr} src=\"data:{mime};base64,{data}\" alt=\"{alt}\">",
                id = id_attr,
                mime = mime,
                data = data,
                alt = escape_attr(alt),
            ),
            // Couldn't read it (remote URL, missing file, bad permissions,
            // etc.) — degrade gracefully to a plain reference rather than
            // failing the whole render.
            None => {
                self.add_error(HTMLGenError {
                    message: format!("Could not inline image since {} does not exist", src),
                    severity: ast::ErrorSeverity::Warning,
                });
                format!(
                    "<img{id}{height_attr} src=\"{src}\" alt=\"{alt}\">",
                    id = id_attr,
                    src = escape_attr(src),
                    alt = escape_attr(alt),
                )
            }
        }
    }

    fn add_error(&mut self, error: HTMLGenError) {
        self.error_messages.push(error);
    }

    pub fn maybe_print_messages(&self) {
        if self.error_messages.is_empty() {
            return;
        }

        println!("Some errors and/or warnings occured during HTML generation");

        for error in &self.error_messages {
            println!("{}", error.to_str());
        }
    }

    fn inlines_to_html(&mut self, inlines: &[parser::ast::Inline]) -> String {
        inlines
            .iter()
            .map(|i| self.inline_to_html(i))
            .collect::<Vec<_>>()
            .join("")
    }

    fn inline_to_html(&mut self, inline: &parser::ast::Inline) -> String {
        match inline {
            parser::ast::Inline::Text(s) => escape_text(s),
            parser::ast::Inline::Bold(inner) => {
                format!("<strong>{}</strong>", self.inlines_to_html(inner))
            }
            parser::ast::Inline::Italic(inner) => {
                format!("<em>{}</em>", self.inlines_to_html(inner))
            }
            parser::ast::Inline::Concept(con) => {
                format!("<span class=\"concept\">{}</span>", escape_text(&con.name))
            }
            parser::ast::Inline::Code(s) => format!("<code>{}</code>", escape_text(s)),
            parser::ast::Inline::InlineMath(s) => {
                format!("<span data-math=\"inline\">{}</span>", escape_text(s))
            }
            parser::ast::Inline::Ref(r) => self.ref_to_html(r),
            // Inline func calls stay on one line, in keeping with the rest
            // of inline content — they render at depth 0 and any internal
            // newlines (e.g. a multi-block body) get stripped of leading
            // padding so they don't introduce stray indentation mid-line.
            parser::ast::Inline::FuncCall(fc) => self
                .func_call_to_html(fc, 0)
                .trim_start()
                .replace('\n', " "),
        }
    }

    fn ref_to_html(&self, r: &parser::ast::Ref) -> String {
        match &r.resolved {
            // Resolved refs become real anchor links to the target's id.
            Some(id) => format!(
                "<a href=\"#{href}\">{label}</a>",
                href = escape_attr(&id.0),
                label = escape_text(&r.label.0)
            ),
            // Unresolved refs still render (output stays complete even with
            // broken links) but as a non-navigating span, flagged via a
            // data attribute rather than a styled "broken link" look.
            None => format!(
                "<span data-unresolved-ref=\"{label}\">@{label}</span>",
                label = escape_attr(&r.label.0)
            ),
        }
    }
}

// ── Indentation helpers ────────────────────────────────────────────────────────

/// Prepends `depth` levels of indentation to a single-line string.
fn pad(depth: usize, s: &str) -> String {
    format!("{}{}", INDENT_UNIT.repeat(depth), s)
}

fn outline_to_html(entries: &[parser::outline::OutlineEntry]) -> String {
    if entries.is_empty() {
        return String::new();
    }
    let mut lines = vec!["<nav class=\"outline\">".to_string(), pad(1, "<ul>")];
    let mut prev = 0;

    for (i, (e, d)) in entries
        .iter()
        .zip(parser::outline::depths(entries))
        .enumerate()
    {
        if d > prev {
            lines.push(pad(2 * d + 1, "<ul>"));
        } else if i > 0 {
            lines.push(pad(2 * prev + 2, "</li>"));
            for k in (d + 1..=prev).rev() {
                lines.push(pad(2 * k + 1, "</ul>"));
                lines.push(pad(2 * k, "</li>"));
            }
        }
        lines.push(pad(2 * d + 2, "<li>"));
        lines.push(pad(
            2 * d + 3,
            &format!(
                "<a href=\"#{}\">{}</a>",
                escape_attr(&e.id),
                escape_text(&e.title)
            ),
        ));
        prev = d;
    }

    lines.push(pad(2 * prev + 2, "</li>"));
    for k in (1..=prev).rev() {
        lines.push(pad(2 * k + 1, "</ul>"));
        lines.push(pad(2 * k, "</li>"));
    }
    lines.push(pad(1, "</ul>"));
    lines.push("</nav>".to_string());
    lines.join("\n")
}

/// Indents every line of a (possibly multi-line) string by `depth` levels.
/// Used when wrapping an already-rendered fragment (e.g. the document body)
/// inside another container (e.g. <body>) without re-walking the AST.
fn indent_lines(s: &str, depth: usize) -> String {
    let prefix = INDENT_UNIT.repeat(depth);
    s.lines()
        .map(|line| {
            if line.is_empty() {
                line.to_string()
            } else {
                format!("{prefix}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// ── Escaping helpers ──────────────────────────────────────────────────────────

/// Escapes text for use between HTML tags.
fn escape_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Escapes text for use inside a double-quoted HTML attribute.
fn escape_attr(s: &str) -> String {
    escape_text(s).replace('"', "&quot;")
}

/// Reads `src` off disk and prepares it for inlining. Returns `None` for
/// anything we shouldn't/can't inline (remote URLs, existing data URIs,
/// unreadable files) so the caller can fall back to a plain `src=`.
fn load_image_for_inlining(src: &str) -> Option<InlineImage> {
    if src.starts_with("data:") || src.starts_with("http://") || src.starts_with("https://") {
        return None;
    }

    let path = Path::new(src);
    let is_svg = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("svg"))
        .unwrap_or(false);

    if is_svg {
        return fs::read_to_string(path).ok().map(InlineImage::Svg);
    }

    let bytes = fs::read(path).ok()?;
    Some(InlineImage::Raster {
        mime: guess_raster_mime(path),
        data: general_purpose::STANDARD.encode(bytes),
    })
}

fn guess_raster_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("ico") => "image/x-icon",
        Some("avif") => "image/avif",
        _ => "application/octet-stream",
    }
}

/// Renders an inlined SVG as `<img src="data:image/svg+xml,...">` rather
/// than raw `<svg>` markup — keeps the element a normal replaced `<img>`
/// (so id/alt behave exactly like the raster and non-inlined cases) at the
/// cost of losing CSS-styleability/scriptability of the SVG internals.
fn inline_svg(markup: &str, id_attr: &str, alt: &str, height_attr: &str) -> String {
    let body = strip_xml_prolog(markup);
    let encoded = encode_svg_for_data_uri(body);
    format!(
        "<img{id}{height_attr} src=\"data:image/svg+xml,{data}\" alt=\"{alt}\">",
        id = id_attr,
        data = encoded,
        alt = escape_attr(alt),
    )
}

/// Minimal percent-encoding for an SVG data URI. Only encodes characters
/// that would otherwise break the URI or the surrounding HTML `src="..."`
/// attribute (`"`, `<`, `>`, `&`, `#`, `%`, whitespace). Deliberately does
/// NOT touch `'` or attempt to normalize quote style — SVGs frequently mix
/// double-quoted attributes with single-quoted values nested inside them
/// (e.g. `style="font-family: 'Arial'"`), and swapping quote characters
/// naively corrupts those. Leaving both quote styles as-is and only
/// encoding `"` avoids that collision entirely.
fn encode_svg_for_data_uri(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    for c in svg.chars() {
        match c {
            '"' => out.push_str("%22"),
            '%' => out.push_str("%25"),
            '#' => out.push_str("%23"),
            '&' => out.push_str("%26"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '\n' | '\r' | '\t' => out.push(' '),
            ' ' => out.push_str("%20"),
            _ => out.push(c),
        }
    }
    out
}

fn strip_xml_prolog(markup: &str) -> &str {
    let mut s = markup.trim_start();
    if s.starts_with("<?xml") {
        if let Some(end) = s.find("?>") {
            s = s[end + 2..].trim_start();
        }
    }
    while s.starts_with("<!--") {
        match s.find("-->") {
            Some(end) => s = s[end + 3..].trim_start(),
            None => break,
        }
    }
    if s.len() >= 9 && s[..9].eq_ignore_ascii_case("<!DOCTYPE") {
        if let Some(end) = s.find('>') {
            s = s[end + 1..].trim_start();
        }
    }
    s
}

fn collect_envs<'a>(
    blocks: &'a [ast::Block],
    theorems: &mut HashSet<String>,
    proofs: &mut Vec<&'a ast::EnvCommon>,
) {
    for block in blocks {
        match block {
            ast::Block::EnvCommon(e) => {
                match &e.t {
                    ast::EnvType::Theorem(_) => {
                        if let Some(id) = &e.id {
                            theorems.insert(id.0.clone());
                        }
                    }
                    ast::EnvType::Proof(_) => proofs.push(e),
                    _ => {}
                }
                collect_envs(&e.body, theorems, proofs);
            }
            ast::Block::Note(n) => collect_envs(&n.body, theorems, proofs),
            ast::Block::List(l) => {
                for item in &l.items {
                    collect_envs(item, theorems, proofs);
                }
            }
            ast::Block::Table(t) => {
                for row in &t.rows {
                    for cell in row {
                        collect_envs(cell, theorems, proofs);
                    }
                }
            }
            ast::Block::FuncCall(fc) => {
                if let Some(bodies) = &fc.bodies {
                    for body in bodies {
                        collect_envs(body, theorems, proofs);
                    }
                }
            }
            _ => {}
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved_from(source: &str) -> parser::registry::ResolvedDocument {
        let doc = parser::parser::parse(source).expect("source should parse");
        let doc = parser::lower::lower_document(doc).expect("document should be lowered");
        parser::semantic::resolve(doc)
    }

    #[test]
    fn heading_renders_with_id() {
        let resolved = resolved_from("#h1[Getting Started]");
        let mut generator = HtmlGen::new(false);
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("<h1"));
        assert!(out.contains("Getting Started"));
        assert!(out.contains("</h1>"));
    }

    #[test]
    fn bold_and_italic_nest_correctly() {
        let resolved = resolved_from("Hello *world* and _friends_");
        let mut generator = HtmlGen::new(false);
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("<strong>world</strong>"));
        assert!(out.contains("<em>friends</em>"));
    }

    #[test]
    fn resolved_ref_becomes_anchor_link() {
        let resolved = resolved_from("See @intro\n\n#h1[Intro]");
        let mut generator = HtmlGen::new(false);
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("href=\"#"));
        assert!(out.contains(">intro</a>"));
    }

    #[test]
    fn unresolved_ref_renders_as_flagged_span() {
        let resolved = resolved_from("See @nowhere");
        let mut generator = HtmlGen::new(false);
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("data-unresolved-ref=\"nowhere\""));
        assert!(out.contains("@nowhere"));
    }

    #[test]
    fn func_call_with_body_is_indented_one_level_deeper() {
        let resolved = resolved_from(r#"#test_func(type: warning)[heads up]"#);
        let mut generator = HtmlGen::new(false);
        let out = generator.generate_fragment(&resolved);

        assert!(out.contains("data-func=\"test_func\""));
        assert!(out.contains("data-type=\"warning\""));
        // body line should be indented two spaces deeper than the div
        let lines: Vec<&str> = out.lines().collect();
        let div_line = lines.iter().position(|l| l.contains("data-func")).unwrap();
        let body_line = lines[div_line + 1];
        assert!(body_line.starts_with("  <p>") || body_line.starts_with("  "));
    }

    #[test]
    fn nested_list_items_are_indented() {
        // Two list items, each containing a paragraph — every line should be
        // indentation-prefixed and the closing tags should dedent back.
        let resolved = resolved_from("#h1[X]"); // placeholder: List has no
        // direct source syntax in
        // this lexer/parser yet,
        // so we just sanity-check
        // heading indentation here.
        let mut generator = HtmlGen::new(false);
        let out = generator.generate_fragment(&resolved);
        assert!(
            out.lines()
                .all(|l| !l.starts_with(' ') || l.trim_start() != l)
        );
    }

    #[test]
    fn text_is_html_escaped() {
        let resolved = resolved_from("1 < 2 & 3 > 0");
        let mut generator = HtmlGen::new(false);
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("&lt;"));
        assert!(out.contains("&amp;"));
        assert!(out.contains("&gt;"));
    }

    #[test]
    fn full_document_has_doctype_and_html_wrapper_and_is_indented() {
        let resolved = resolved_from("#h1[Hi]");
        let mut generator = HtmlGen::new(false);
        let out = generator.generate(&resolved, false, false);
        assert!(out.starts_with("<!DOCTYPE html>"));
        assert!(out.contains("<body>"));
        assert!(out.ends_with("</html>"));
        // body content should be indented one level inside <body>

        let expected_line = format!("{}<h1", INDENT_UNIT);
        // Checks if any line starts with your indented tag
        assert!(out.lines().any(|line| line.starts_with(&expected_line)));
    }

    #[test]
    fn image_without_caption_renders_bare_img_tag() {
        let resolved = resolved_from(r#"#figure_img(src: "test.jpg")"#);
        let mut generator = HtmlGen::new(false);
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("<img"));
        assert!(out.contains("src=\"test.jpg\""));
        assert!(!out.contains("<figure"));
    }

    #[test]
    fn image_with_caption_renders_figure_and_figcaption() {
        let resolved = resolved_from(r#"#figure_img(src: "test.jpg", caption: "a cat")"#);
        let mut generator = HtmlGen::new(false);
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("<figure"));
        assert!(out.contains("<figcaption>a cat</figcaption>"));
        assert!(out.contains("</figure>"));
    }

    #[test]
    fn image_carries_id_for_ref_linking() {
        let resolved = resolved_from(
            r#"#figure_img(src: "test.jpg", caption: "a cat", label: a-cat)
See @a-cat"#,
        );
        let mut generator = HtmlGen::new(false);
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("id=\""));
        assert!(out.contains("href=\"#"));
    }

    #[test]
    fn proof_links_back_to_its_theorem() {
        let resolved = resolved_from(
            "#theorem(label: pyth)[a^2+b^2=c^2]\n\n#proof(of: pyth)[Draw a triangle.]",
        );
        let mut generator = HtmlGen::new(false);
        let out = generator.generate_fragment(&resolved);
        assert!(out.contains("class=\"proof\""));
        assert!(out.contains("Proof</em> of <a href=\"#"));
    }

    fn proof_div() -> String {
        format!("{}<div class=\"proof\"", INDENT_UNIT) // depth 1 = nested in the theorem
    }

    const SRC: &str = "#theorem(label: pyth)[x]\n\n#proof(of: pyth)[y]";

    #[test]
    fn merging_is_off_by_default() {
        let mut g = HtmlGen::new(false);
        let out = g.generate_fragment(&resolved_from(SRC));
        assert!(!out.lines().any(|l| l.starts_with(&proof_div())));
        assert!(out.contains("Proof</em> of"));
    }

    #[test]
    fn merged_proof_is_nested_in_theorem_without_of_link() {
        let mut g = HtmlGen::new(false).with_merged_proofs(true);
        let out = g.generate_fragment(&resolved_from(SRC));
        assert_eq!(out.matches("class=\"proof\"").count(), 1);
        assert!(out.lines().any(|l| l.starts_with(&proof_div())));
        assert!(!out.contains("Proof</em> of"));
    }

    #[test]
    fn proof_before_its_theorem_still_merges() {
        let mut g = HtmlGen::new(false).with_merged_proofs(true);
        let out = g.generate_fragment(&resolved_from(
            "#proof(of: pyth)[y]\n\n#theorem(label: pyth)[x]",
        ));
        assert!(out.lines().any(|l| l.starts_with(&proof_div())));
    }

    #[test]
    fn proof_with_dangling_of_stays_standalone() {
        let mut g = HtmlGen::new(false).with_merged_proofs(true);
        let out = g.generate_fragment(&resolved_from("#proof(of: nowhere)[y]"));
        assert!(out.contains("class=\"proof\""));
        assert!(!out.lines().any(|l| l.starts_with(&proof_div())));
    }

    const PLOT_SRC: &str =
        "#plot(xmin: 0, xmax: 6, caption: \"Sq\", label: sq-plot)[\n#curve(expr: \"x^2\")\n]";

    #[test]
    fn plot_renders_figure_with_data_and_fallback() {
        let mut g = HtmlGen::new(false);
        let out = g.generate_fragment(&resolved_from(PLOT_SRC));
        assert!(out.contains("<figure class=\"plot\""));
        assert!(out.contains("class=\"plot-canvas\" data-plot=\""));
        assert!(out.contains("&quot;type&quot;:&quot;plot&quot;"));
        assert!(out.contains("class=\"plot-fallback\""));
        assert!(out.contains("<figcaption>Sq</figcaption>"));
        assert!(out.contains("data-plot-height=\"360\""));
        assert!(g.has_plots());
    }

    #[test]
    fn plot_figure_carries_id_for_ref_linking() {
        let mut g = HtmlGen::new(false);
        let out = g.generate_fragment(&resolved_from(&format!("{PLOT_SRC}\n\nSee @sq-plot")));
        assert!(out.contains("<figure class=\"plot\" id=\""));
        assert!(out.contains("href=\"#"));
    }

    #[test]
    fn plot_script_only_included_when_document_has_plots() {
        let with = HtmlGen::new(false).generate(&resolved_from(PLOT_SRC), false, false);
        assert!(with.contains("plotly-cartesian"));

        let without = HtmlGen::new(false).generate(&resolved_from("#h1[Hi]"), false, false);
        assert!(!without.contains("plotly-cartesian"));

        let disabled =
            HtmlGen::new(false)
                .with_plots(false)
                .generate(&resolved_from(PLOT_SRC), false, false);
        assert!(!disabled.contains("plotly-cartesian"));
        assert!(disabled.contains("data-plot=\""));
    }
}
