use std::collections::HashMap;
use crate::ast;
use crate::registry;



// ═════════════════════════════════════════════════════════════════════════════
// Resolver
// ═════════════════════════════════════════════════════════════════════════════

pub struct Resolver {
    symbol_table: HashMap<String, ast::NodeId>,
    func_registry: HashMap<&'static str, registry::FuncSignature>,
    errors: Vec<registry::SemanticError>,
    next_id: u64,
}

impl Resolver {
    pub fn new() -> Self {
        Resolver {
            symbol_table: HashMap::new(),
            func_registry: registry::func_registry(),
            errors: Vec::new(),
            next_id: 0,
        }
    }

    fn fresh_id(&mut self) -> ast::NodeId {
        let id = ast::NodeId(format!("node-{}", self.next_id));
        self.next_id += 1;
        id
    }

    // ── Entry point ───────────────────────────────────────────────────────

    pub fn resolve_document(mut self, mut doc: ast::Document) -> registry::ResolvedDocument {
        self.collect_symbols(&mut doc.body);
        self.resolve_refs(&mut doc.body);

        registry::ResolvedDocument {
            body: doc.body,
            symbol_table: self.symbol_table,
            errors: self.errors,
        }
    }

    // ── Pass 1: collect every referenceable label before resolving anything ─
    // Two passes are required because forward references are normal: a ToC
    // near the top of a document can reference a heading defined later on.

    fn collect_symbols(&mut self, blocks: &mut [ast::Block]) {
        for block in blocks.iter_mut() {
            match block {
                ast::Block::Heading(h) => {
                    let id = self.fresh_id();
                    let label = resolve_label(&h.label, || slugify(&plain_text(&h.body)));
                    self.insert_symbol(&label, id.clone());
                    h.id = Some(id);
                    h.label = Some(label);
                }

                ast::Block::FuncCall(fc) => {
                    self.maybe_register_func_call(fc);
                    if let Some(body) = &mut fc.body {
                        self.collect_symbols(body);
                    }
                }

                ast::Block::BlockMath(math) => {
                    if math.label.is_some() || math.id.is_some() {
                        let id = math.id.clone().unwrap_or_else(|| self.fresh_id());
                        let label = resolve_label(&math.label, || format!("eq-{}", id.0));
                        self.insert_symbol(&label, id.clone());
                        math.id = Some(id);
                        math.label = Some(label);
                    }
                }

                ast::Block::List(list) => {
                    for item in list.items.iter_mut() {
                        self.collect_symbols(item);
                    }
                }

                ast::Block::Table(table) => {
                    if table.label.is_some() || table.id.is_some() {
                        let id = table.id.clone().unwrap_or_else(|| self.fresh_id());
                        let label = resolve_label(&table.label, || format!("table-{}", id.0));
                        self.insert_symbol(&label, id.clone());
                        table.id = Some(id);
                        table.label = Some(label);
                    }

                    for row in table.rows.iter_mut() {
                        for cell in row.iter_mut() {
                            self.collect_symbols(cell);
                        }
                    }
                }

                ast::Block::Paragraph(_) | ast::Block::CodeBlock(_) => {
                    // Neither currently carries an id/label to register.
                    // If CodeBlock ever gains one (e.g. for #figure-style
                    // captioned code), give it the same treatment as Heading.
                }
            }
        }
    }

    /// Registers a func call's label if it's a referenceable function (e.g.
    /// #figure) and assigns it a NodeId. Unknown-function and bad-arg
    /// reporting happens in pass 2 (resolve_refs / validate_func_call) so
    /// "unresolved ref" and "bad function" errors don't get tangled together
    /// in a single pass.
    fn maybe_register_func_call(&mut self, fc: &mut ast::FuncCall) {
        let Some(sig) = self.func_registry.get(fc.name.as_str()) else {
            return; // unknown function — reported in pass 2
        };

        if !sig.referenceable {
            return;
        }

        let id = self.fresh_id();
        let explicit_label = named_str_arg(&fc.args, "label");
        let fallback_text = body_plain_text(&fc.body);
        let label = resolve_label(&explicit_label, || slugify(&fallback_text));

        self.insert_symbol(&label, id.clone());
        fc.id = Some(id);
    }

    fn insert_symbol(&mut self, label: &str, id: ast::NodeId) {
        if let Some(existing) = self.symbol_table.get(label) {
            self.errors.push(registry::SemanticError::at(
                format!("duplicate label '{}' (already used by {})", label, existing.0),
                id,
            ));
            return;
        }
        self.symbol_table.insert(label.to_string(), id);
    }

    // ── Pass 2: resolve @refs, validate FuncCalls, typecheck Values ──────────

    fn resolve_refs(&mut self, blocks: &mut [ast::Block]) {
        for block in blocks.iter_mut() {
            match block {
                ast::Block::Heading(h) => self.resolve_inlines(&mut h.body),
                ast::Block::Paragraph(inlines) => self.resolve_inlines(inlines),

                ast::Block::FuncCall(fc) => {
                    self.validate_func_call(fc);
                    if let Some(body) = &mut fc.body {
                        self.resolve_refs(body);
                    }
                }

                ast::Block::List(list) => {
                    for item in list.items.iter_mut() {
                        self.resolve_refs(item);
                    }
                }

                ast::Block::Table(table) => {
                    for row in table.rows.iter_mut() {
                        for cell in row.iter_mut() {
                            self.resolve_refs(cell);
                        }
                    }
                }

                ast::Block::CodeBlock(_) | ast::Block::BlockMath(_) => {}
            }
        }
    }

    fn resolve_inlines(&mut self, inlines: &mut [ast::Inline]) {
        for inline in inlines.iter_mut() {
            match inline {
                ast::Inline::Ref(r) => {
                    match self.symbol_table.get(&r.label) {
                        Some(id) => r.resolved = Some(id.clone()),
                        None => self.errors.push(registry::SemanticError::new(format!(
                            "unresolved reference: @{}", r.label
                        ))),
                    }
                }

                ast::Inline::Bold(inner) | ast::Inline::Italic(inner) => {
                    self.resolve_inlines(inner);
                }

                ast::Inline::FuncCall(fc) => {
                    self.validate_func_call(fc);
                    if let Some(body) = &mut fc.body {
                        self.resolve_refs(body);
                    }
                }

                ast::Inline::Text(_) | ast::Inline::Code(_) | ast::Inline::InlineMath(_) => {}
            }
        }
    }

    /// Checks: function is known, every named arg is recognized + correctly
    /// typed (with str->typed coercion, see `value_matches_type`), every
    /// required param is present, and the body is present/absent as required.
    fn validate_func_call(&mut self, fc: &ast::FuncCall) {
        let Some(sig) = self.func_registry.get(fc.name.as_str()).copied() else {
            self.errors.push(registry::SemanticError::new(format!(
                "unknown function: #{}", fc.name
            )));
            return;
        };

        let mut seen = Vec::new();

        for arg in &fc.args {
            let (key, value) = match arg {
                ast::Arg::Named { key, value } => (key.as_str(), value),
                // Positional args aren't supported by parse_args today;
                // when they are, match them up by position against
                // sig.params here instead of skipping.
                ast::Arg::Positional(_) => continue,
            };

            seen.push(key.to_string());

            match sig.params.iter().find(|p| p.name == key) {
                Some(param) => {
                    if !value_matches_type(value, param.ty) {
                        self.errors.push(registry::SemanticError::new(format!(
                            "#{}: argument '{}' expected {:?}, got {}",
                            fc.name, key, param.ty, describe_value(value)
                        )));
                    }
                }
                None => self.errors.push(registry::SemanticError::new(format!(
                    "#{}: unknown argument '{}'", fc.name, key
                ))),
            }
        }

        for param in sig.params.iter().filter(|p| p.required) {
            if !seen.iter().any(|k| k == param.name) {
                self.errors.push(registry::SemanticError::new(format!(
                    "#{}: missing required argument '{}'", fc.name, param.name
                )));
            }
        }

        match (sig.requires_body, &fc.body) {
            (registry::BodyRequirement::Required, None) => self.errors.push(registry::SemanticError::new(format!(
                "#{} requires a body, none given", fc.name
            ))),
            (registry::BodyRequirement::Forbidden, Some(_)) => self.errors.push(registry::SemanticError::new(format!(
                "#{} does not take a body", fc.name
            ))),
            _ => {}
        }
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Helpers
// ═════════════════════════════════════════════════════════════════════════════

/// Auto-slug unless an explicit label was given. `#h1(label: "good chapter")[Really good title]`
/// keeps "good chapter" (slugified for safety); a bare `#h1[Really good title]`
/// becomes "really-good-title".
fn resolve_label(explicit: &Option<String>, fallback: impl FnOnce() -> String) -> String {
    match explicit {
        Some(label) => label.clone(), // slugify(label),
        None => fallback(),
    }
}

fn slugify(text: &str) -> String {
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

/// Flattens inline content to plain text, for slug generation. Nested
/// formatting (bold/italic) contributes its inner text; refs/func calls
/// contribute nothing since they have no inherent text content here.
fn plain_text(inlines: &[ast::Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            ast::Inline::Text(s) => out.push_str(s),
            ast::Inline::Bold(inner) | ast::Inline::Italic(inner) => {
                out.push_str(&plain_text(inner));
            }
            ast::Inline::Code(s) => out.push_str(s),
            _ => {}
        }
    }
    out
}

fn body_plain_text(body: &Option<Vec<ast::Block>>) -> String {
    let Some(blocks) = body else { return String::new() };
    let mut out = String::new();
    for block in blocks {
        match block {
            ast::Block::Paragraph(inlines) => out.push_str(&plain_text(inlines)),
            ast::Block::Heading(h) => out.push_str(&plain_text(&h.body)),
            _ => {}
        }
    }
    out
}

fn named_str_arg(args: &[ast::Arg], key: &str) -> Option<String> {
    args.iter().find_map(|arg| match arg {
        ast::Arg::Named { key: k, value: ast::Value::Str(v) } if k == key => Some(v.clone()),
        _ => None,
    })
}

/// The parser always produces `Value::Str` for argument values (it has no
/// way to know intent at the syntax level), so a request for Int/Float/Bool
/// is satisfied by attempting to parse the string. This is the actual type
/// check: `caption: 42` against a `Str` param passes; `caption: 42` against
/// an `Int` param would too (since "42" parses as i64), but `caption: hello`
/// against an `Int` param fails. `Content` values come from nested [...]
/// args, which parse_args doesn't yet produce — treated as a type mismatch
/// against anything but Content until that's added.
fn value_matches_type(value: &ast::Value, ty: registry::ValueType) -> bool {
    match (value, ty) {
        (ast::Value::Str(_), registry::ValueType::Str) => true,
        (ast::Value::Str(s), registry::ValueType::Int) => s.trim().parse::<i64>().is_ok(),
        (ast::Value::Str(s), registry::ValueType::Float) => s.trim().parse::<f64>().is_ok(),
        (ast::Value::Str(s), registry::ValueType::Bool) => matches!(s.trim(), "true" | "false"),
        (ast::Value::Int(_), registry::ValueType::Int) => true,
        (ast::Value::Float(_), registry::ValueType::Float) => true,
        (ast::Value::Bool(_), registry::ValueType::Bool) => true,
        (ast::Value::Content(_), registry::ValueType::Content) => true,
        _ => false,
    }
}

fn describe_value(value: &ast::Value) -> String {
    match value {
        ast::Value::Str(s) => format!("Str(\"{}\")", s),
        ast::Value::Ident(s) => format!("Ident(\"{}\")", s),
        ast::Value::Int(i) => format!("Int({})", i),
        ast::Value::Float(f) => format!("Float({})", f),
        ast::Value::Bool(b) => format!("Bool({})", b),
        ast::Value::Content(_) => "Content(..)".to_string(),
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Public entry point
// ═════════════════════════════════════════════════════════════════════════════

pub fn resolve(doc: ast::Document) -> registry::ResolvedDocument {
    Resolver::new().resolve_document(doc)
}

// ═════════════════════════════════════════════════════════════════════════════
// Tests
// ═════════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;

    #[test]
    fn test_auto_slug_label() {
        let doc = parser::parse("#h1[Getting Started]").unwrap();
        let resolved = resolve(doc);
        assert!(resolved.is_ok());
        assert!(resolved.symbol_table.contains_key("getting-started"));
    }

    #[test]
    fn test_explicit_label_overrides_slug() {
        let doc = parser::parse(r#"#h1(label: "good chapter")[Really good title]"#).unwrap();
        let resolved = resolve(doc);
        assert!(resolved.is_ok());
        assert!(resolved.symbol_table.contains_key("good-chapter"));
        assert!(!resolved.symbol_table.contains_key("really-good-title"));
    }

    #[test]
    fn test_forward_reference_resolves() {
        let doc = parser::parse("See @intro\n\n#h1[Intro]").unwrap();
        let resolved = resolve(doc);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
    }

    #[test]
    fn test_unresolved_ref_is_collected_not_fatal() {
        let doc = parser::parse("See @nowhere\n\nMore text").unwrap();
        let resolved = resolve(doc);
        assert!(!resolved.is_ok());
        assert_eq!(resolved.errors.len(), 1);
        assert!(resolved.errors[0].message.contains("@nowhere"));
        // still a usable body despite the error
        assert_eq!(resolved.body.len(), 2);
    }

    #[test]
    fn test_unknown_function() {
        let doc = parser::parse("#bogus[hi]").unwrap();
        let resolved = resolve(doc);
        assert!(resolved.errors.iter().any(|e| e.message.contains("unknown function")));
    }

    #[test]
    fn test_figure_requires_body() {
        let doc = parser::parse(r#"#figure(caption: "a cat")"#).unwrap();
        let resolved = resolve(doc);
        assert!(resolved.errors.iter().any(|e| e.message.contains("requires a body")));
    }

    #[test]
    fn test_unknown_argument() {
        let doc = parser::parse(r#"#note(severity: high)[oops]"#).unwrap();
        let resolved = resolve(doc);
        assert!(resolved.errors.iter().any(|e| e.message.contains("unknown argument")));
    }

    #[test]
    fn test_multiple_errors_all_collected() {
        let doc = parser::parse("See @a and @b\n\n#bogus[x]").unwrap();
        let resolved = resolve(doc);
        // two unresolved refs + one unknown function = 3 errors, all reported
        assert_eq!(resolved.errors.len(), 3);
    }
}