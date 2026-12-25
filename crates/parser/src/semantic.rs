use crate::ast::NodeId;
use crate::ast::{self, DocDBError};
use crate::registry;
use std::collections::HashMap;
use uuid::Uuid;

// ═════════════════════════════════════════════════════════════════════════════
// Resolver
// ═════════════════════════════════════════════════════════════════════════════

pub struct Resolver {
    symbol_table: HashMap<ast::NodeId, ast::NodeId>,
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

                    // Set before label resolution so every heading can be linked to
                    h.id = Some(id.clone());

                    let label = match resolve_label(&h.label, || plain_text(&h.body)) {
                        Ok(label) => label,
                        Err(e) => {
                            self.errors.push(registry::SemanticError::new(format!(
                                "Resolved label for heading contained illegal characters: {}",
                                e.get_printable_message()
                            )));
                            continue;
                        }
                    };
                    self.insert_symbol(label.clone(), id);
                    h.label = Some(label);
                }

                ast::Block::EnvCommon(e) => {
                    let id = self.fresh_id();
                    let label = e
                        .label
                        .take()
                        .unwrap_or_else(|| NodeId::new(&Uuid::new_v4().to_string()));
                    self.insert_symbol(label.clone(), id.clone());

                    e.label = Some(label);
                    e.id = Some(id);
                    self.collect_symbols(&mut e.body)
                }

                ast::Block::Plot(p) => {
                    let id = self.fresh_id();
                    let label = p
                        .label
                        .take()
                        .unwrap_or_else(|| NodeId::new(&Uuid::new_v4().to_string()));
                    self.insert_symbol(label.clone(), id.clone());

                    p.label = Some(label);
                    p.id = Some(id);
                }

                ast::Block::Note(note) => self.collect_symbols(&mut note.body),

                ast::Block::FuncCall(fc) => {
                    self.maybe_register_func_call(fc);
                    if let Some(content_blocks) = &mut fc.bodies {
                        for content_block in content_blocks {
                            self.collect_symbols(content_block);
                        }
                    }
                }

                ast::Block::BlockMath(math) => {
                    if math.label.is_some() || math.id.is_some() {
                        let id = math.id.clone().unwrap_or_else(|| self.fresh_id());
                        let label = match resolve_label(&math.label, || format!("eq-{}", id.0)) {
                            Ok(l) => l,
                            Err(e) => {
                                self.errors.push(registry::SemanticError::new(format!("Resolved label for block math contained illegal characters: {}", e.get_printable_message())) );
                                continue;
                            }
                        };

                        self.insert_symbol(label.clone(), id.clone());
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
                        let label: NodeId =
                            match resolve_label(&table.label, || format!("table-{}", id.0)) {
                                Ok(l) => l,
                                Err(e) => {
                                    self.errors.push(registry::SemanticError::new(format!(
                                        "Resolved label for table contained illegal characters: {}",
                                        e.get_printable_message()
                                    )));
                                    continue;
                                }
                            };
                        self.insert_symbol(label.clone(), id.clone());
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

                ast::Block::Image(img) => {
                    let id = self.fresh_id();
                    // let fallback_text = img.caption.clone().unwrap_or_else(|| img.src.clone());
                    let label: NodeId =
                        match resolve_label(&img.label, || format!("image-{}", id.0)) {
                            Ok(l) => l,
                            Err(e) => {
                                self.errors.push(registry::SemanticError::new(format!(
                                    "Resolved label for image contained illegal characters: {}",
                                    e.get_printable_message()
                                )));
                                continue;
                            }
                        };

                    self.insert_symbol(label, id.clone());
                    img.id = Some(id);
                    // img.label set to the resolved NodeId/label per however Table does it today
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

        let id: NodeId = self.fresh_id();
        let explicit_label =
            named_str_arg(&fc.args, "label").and_then(|r| match ast::NodeId::from_str(&r) {
                Ok(id) => Some(id),
                Err(e) => {
                    self.errors.push(registry::SemanticError::new(format!(
                        "Function call label contained illegal characters: {e}"
                    )));
                    None
                }
            });

        let fallback_text = bodies_plain_text(&fc.bodies);
        let label = match resolve_label(&explicit_label, || ast::slugify(&fallback_text)) {
            Ok(r) => r,
            Err(e) => {
                self.errors.push(registry::SemanticError::new(format!(
                    "Function call label contained illegal characters: {}",
                    e.message
                )));
                return;
            }
        };

        self.insert_symbol(label, id.clone());
        fc.id = Some(id);
    }

    fn insert_symbol(&mut self, label: ast::NodeId, id: ast::NodeId) {
        if let Some(existing) = self.symbol_table.get(&label) {
            self.errors.push(registry::SemanticError::at(
                format!(
                    "duplicate label '{}' (already used by {})",
                    label.0, existing.0
                ),
                id,
            ));
            return;
        }
        self.symbol_table.insert(label, id);
    }

    // ── Pass 2: resolve @refs, validate FuncCalls, typecheck Values ──────────

    fn resolve_refs(&mut self, blocks: &mut [ast::Block]) {
        for block in blocks.iter_mut() {
            match block {
                ast::Block::Heading(h) => self.resolve_inlines(&mut h.body),
                ast::Block::Paragraph(inlines) => self.resolve_inlines(inlines),

                ast::Block::FuncCall(fc) => {
                    self.validate_func_call(fc);
                    if let Some(bodies) = &mut fc.bodies {
                        for body in bodies {
                            self.resolve_refs(body);
                        }
                    }
                }

                ast::Block::EnvCommon(e) => {
                    if let ast::EnvType::Proof(p) = &mut e.t {
                        if let Some(r) = &mut p.of {
                            match self.symbol_table.get(&r.label) {
                                Some(id) => r.resolved = Some(id.clone()),
                                None => self.errors.push(registry::SemanticError::new(format!(
                                    "#proof: unresolved theorem @{}",
                                    r.label.0
                                ))),
                            }
                        }
                    }
                    self.resolve_refs(&mut e.body);
                }

                ast::Block::Note(note) => {
                    self.resolve_refs(&mut note.body);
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

                ast::Block::CodeBlock(_)
                | ast::Block::BlockMath(_)
                | ast::Block::Image(_)
                | ast::Block::Plot(_) => {}
            }
        }
    }

    fn resolve_inlines(&mut self, inlines: &mut [ast::Inline]) {
        for inline in inlines.iter_mut() {
            match inline {
                ast::Inline::Ref(r) => match self.symbol_table.get(&r.label) {
                    Some(id) => r.resolved = Some(id.clone()),
                    None => self.errors.push(registry::SemanticError::new(format!(
                        "unresolved reference: @{}",
                        r.label.0
                    ))),
                },

                ast::Inline::Bold(inner) | ast::Inline::Italic(inner) => {
                    self.resolve_inlines(inner);
                }

                ast::Inline::FuncCall(fc) => {
                    self.validate_func_call(fc);
                    if let Some(bodies) = &mut fc.bodies {
                        for body in bodies {
                            self.resolve_refs(body);
                        }
                    }
                }

                ast::Inline::Text(_)
                | ast::Inline::Code(_)
                | ast::Inline::InlineMath(_)
                | ast::Inline::Concept(_) => {}
            }
        }
    }

    /// Checks: function is known, every named arg is recognized + correctly
    /// typed (with str->typed coercion, see `value_matches_type`), every
    /// required param is present, and the body is present/absent as required.
    fn validate_func_call(&mut self, fc: &ast::FuncCall) {
        let Some(sig) = self.func_registry.get(fc.name.as_str()).copied() else {
            self.errors.push(registry::SemanticError::new(format!(
                "unknown function: #{}",
                fc.name.0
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
                            fc.name.0,
                            key,
                            param.ty,
                            describe_value(value)
                        )));
                    }
                }
                None => self.errors.push(registry::SemanticError::new(format!(
                    "#{}: unknown argument '{}'",
                    fc.name.0, key
                ))),
            }
        }

        for param in sig.params.iter().filter(|p| p.required) {
            if !seen.iter().any(|k| k == param.name) {
                self.errors.push(registry::SemanticError::new(format!(
                    "#{}: missing required argument '{}'",
                    fc.name.0, param.name
                )));
            }
        }

        match (sig.requires_body, &fc.bodies) {
            (registry::BodyRequirement::Required, None) => self.errors.push(
                registry::SemanticError::new(format!("#{} requires a body, none given", fc.name.0)),
            ),
            (registry::BodyRequirement::Forbidden, Some(_)) => self.errors.push(
                registry::SemanticError::new(format!("#{} does not take a body", fc.name.0)),
            ),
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
fn resolve_label(
    explicit: &Option<NodeId>,
    fallback: impl FnOnce() -> String,
) -> Result<NodeId, ast::ParseError> {
    if let Some(label) = explicit {
        return Ok(label.clone());
    }

    ast::NodeId::from_str(&fallback()).map_err(|e| ast::ParseError::new(e))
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

fn bodies_plain_text(bodies: &Option<Vec<Vec<ast::Block>>>) -> String {
    match bodies {
        Some(bodies) => {
            let mut out = String::new();
            for body in bodies {
                out.push_str(&body_plain_text(&body));
            }
            out
        }
        None => String::new(),
    }
}

fn body_plain_text(body: &Vec<ast::Block>) -> String {
    let mut out = String::new();
    for block in body {
        match block {
            ast::Block::Paragraph(inlines) => out.push_str(&plain_text(&inlines)),
            ast::Block::Heading(h) => out.push_str(&plain_text(&h.body)),
            _ => {}
        }
    }
    out
}

fn named_str_arg(args: &[ast::Arg], key: &str) -> Option<String> {
    args.iter().find_map(|arg| match arg {
        ast::Arg::Named {
            key: k,
            value: ast::Value::Str(v),
        } if k == key => Some(v.clone()),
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
        ast::Value::Ident(s) => format!("Ident(\"{}\")", s.0),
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
    use crate::ast;
    use crate::parser;

    #[test]
    fn test_auto_slug_label() {
        let doc = parser::parse("#h1[Getting Started]").unwrap();
        let resolved = resolve(doc);
        assert!(resolved.is_ok());
        assert!(
            resolved
                .symbol_table
                .contains_key(&ast::NodeId::from_str("getting-started").unwrap())
        );
    }

    #[test]
    fn test_explicit_label_overrides_slug() {
        let doc = parser::parse(r#"#h1(label: good-chapter)[Really good title]"#).unwrap();
        let resolved = resolve(doc);
        assert!(resolved.is_ok());
        assert!(
            resolved
                .symbol_table
                .contains_key(&ast::NodeId::from_str("good-chapter").unwrap())
        );
        assert!(
            !resolved
                .symbol_table
                .contains_key(&ast::NodeId::from_str("really-good-title").unwrap())
        );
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
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("unknown function"))
        );
    }

    #[test]
    fn test_figure_requires_body() {
        let doc = parser::parse(r#"#figure(caption: "a cat")"#).unwrap();
        let resolved = resolve(doc);
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("requires a body"))
        );
    }

    #[test]
    fn test_unknown_argument() {
        let doc = parser::parse(r#"#note(severity: high)[oops]"#).unwrap();
        let resolved = resolve(doc);
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("unknown argument"))
        );
    }

    #[test]
    fn test_multiple_errors_all_collected() {
        let doc = parser::parse("See @a and @b\n\n#bogus[x]").unwrap();
        let resolved = resolve(doc);
        // two unresolved refs + one unknown function = 3 errors, all reported
        assert_eq!(resolved.errors.len(), 3);
    }
    // ── #deep_dive ────────────────────────────────────────────────────────

    #[test]
    fn deep_dive_with_title_and_body_is_valid() {
        let doc =
            parser::parse(r#"#deep_dive(title: "Why does this work?")[Because of the lemma.]"#)
                .unwrap();
        let resolved = resolve(doc);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
    }

    #[test]
    fn deep_dive_args_are_all_optional() {
        // Both `title` and `label` are required: false, only the body is mandatory.
        let doc = parser::parse("#deep_dive[Just a body]").unwrap();
        let resolved = resolve(doc);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
    }

    #[test]
    fn deep_dive_requires_body() {
        let doc = parser::parse(r#"#deep_dive(title: "Empty")"#).unwrap();
        let resolved = resolve(doc);
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("requires a body"))
        );
    }

    #[test]
    fn deep_dive_unknown_argument_is_reported() {
        let doc = parser::parse(r#"#deep_dive(severity: high)[oops]"#).unwrap();
        let resolved = resolve(doc);
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("unknown argument"))
        );
    }

    #[test]
    fn deep_dive_title_must_be_a_string() {
        // `42` parses as a number, which doesn't satisfy a STR param.
        let doc = parser::parse("#deep_dive(title: 42)[x]").unwrap();
        let resolved = resolve(doc);
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("argument 'title'"))
        );
    }

    #[test]
    fn deep_dive_explicit_label_is_registered_and_gets_id() {
        let doc = parser::parse(r#"#deep_dive(label: "proof-sketch")[details]"#).unwrap();
        let resolved = resolve(doc);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
        assert!(
            resolved
                .symbol_table
                .contains_key(&NodeId::new("proof-sketch"))
        );

        match &resolved.body[0] {
            ast::Block::FuncCall(fc) => {
                assert!(fc.id.is_some(), "referenceable func call must get an id")
            }
            other => panic!("expected FuncCall, got {:?}", other),
        }
    }

    #[test]
    fn deep_dive_without_label_still_registers_one_symbol() {
        // `referenceable: true` means a fallback label is generated even with no `label` arg.
        let doc = parser::parse("#deep_dive[Some body text]").unwrap();
        let resolved = resolve(doc);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
        assert_eq!(resolved.symbol_table.len(), 1);
    }

    #[test]
    fn deep_dive_can_be_referenced_before_and_after_definition() {
        let doc =
            parser::parse("See @dd\n\n#deep_dive(label: \"dd\")[body]\n\nAnd again @dd").unwrap();
        let resolved = resolve(doc);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
    }

    #[test]
    fn deep_dive_duplicate_label_is_an_error() {
        let doc = parser::parse(
            r#"#deep_dive(label: "same")[one]

#deep_dive(label: "same")[two]"#,
        )
        .unwrap();
        let resolved = resolve(doc);
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("duplicate label"))
        );
    }

    #[test]
    fn deep_dive_label_collides_with_heading_label() {
        let doc = parser::parse(
            r#"#h1[Intro]

#deep_dive(label: "intro")[body]"#,
        )
        .unwrap();
        let resolved = resolve(doc);
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("duplicate label"))
        );
    }

    #[test]
    fn refs_inside_deep_dive_body_are_resolved() {
        let doc = parser::parse("#h1[Target]\n\n#deep_dive(label: \"dd\")[See @target]").unwrap();
        let resolved = resolve(doc);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
    }

    #[test]
    fn unresolved_ref_inside_deep_dive_body_is_reported() {
        let doc = parser::parse("#deep_dive[See @nowhere]").unwrap();
        let resolved = resolve(doc);
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("@nowhere"))
        );
    }

    #[test]
    fn headings_inside_deep_dive_are_registered() {
        // collect_symbols recurses into func call bodies.
        let doc = parser::parse("#deep_dive(label: \"dd\")[\n#h2[Inner heading]\n]").unwrap();
        let resolved = resolve(doc);
        assert!(
            resolved
                .symbol_table
                .contains_key(&NodeId::new("inner-heading"))
        );
        assert!(resolved.symbol_table.contains_key(&NodeId::new("dd")));
    }

    #[test]
    fn example_title_and_label_captured_alt() {
        let resolved = resolve_lowered(r#"#example(title: "Fibonacci", label: fib-ex)[F(5) = 5]"#);

        println!("Resolved {:?}", resolved);

        let env = env_of(&resolved.body[0]);
        assert_eq!(env.label, Some(ast::NodeId::new("fib-ex")));
        assert!(
            env.id.is_some(),
            "ids are assigned by semantic::resolve, hence the id should exist"
        );
    }

    // ── Example (EnvType::Example) ────────────────────────────────────────

    fn resolve_lowered(source: &str) -> registry::ResolvedDocument {
        let doc = parser::parse(source).expect("source should parse");
        let doc = crate::lower::lower_document(doc).expect("should lower");
        resolve(doc)
    }

    fn env_of(block: &ast::Block) -> &ast::EnvCommon {
        match block {
            ast::Block::EnvCommon(env) => env,
            other => panic!("expected Block::Env, got {:?}", other),
        }
    }

    #[test]
    fn example_resolves_without_errors() {
        let resolved = resolve_lowered(r#"#example(title: "Fibonacci")[F(5) = 5]"#);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
    }

    #[test]
    fn example_explicit_label_is_registered_and_gets_id() {
        let resolved = resolve_lowered(r#"#example(label: fib-ex)[body]"#);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
        assert!(
            resolved
                .symbol_table
                .contains_key(&ast::NodeId::new("fib-ex"))
        );
        assert!(
            env_of(&resolved.body[0]).id.is_some(),
            "referenceable env must get an id"
        );
    }

    #[test]
    fn example_id_matches_symbol_table_entry() {
        let resolved = resolve_lowered(r#"#example(label: fib-ex)[body]"#);
        let id = env_of(&resolved.body[0]).id.as_ref().unwrap();
        assert_eq!(
            resolved.symbol_table.get(&ast::NodeId::new("fib-ex")),
            Some(id)
        );
    }

    #[test]
    fn example_ref_resolves_forwards_and_backwards() {
        let resolved = resolve_lowered("See @ex\n\n#example(label: ex)[body]\n\nAnd again @ex");
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
    }

    #[test]
    fn example_duplicate_label_is_an_error() {
        let resolved = resolve_lowered("#example(label: same)[one]\n\n#example(label: same)[two]");
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("duplicate label"))
        );
    }

    #[test]
    fn example_label_collides_with_other_environment_kinds() {
        // All env kinds share one label namespace, so this is the cross-type collision check.
        let resolved = resolve_lowered("#definition(label: x)[def]\n\n#example(label: x)[ex]");
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("duplicate label"))
        );
    }

    #[test]
    fn example_label_collides_with_heading_label() {
        let resolved = resolve_lowered("#h1[Intro]\n\n#example(label: intro)[ex]");
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("duplicate label"))
        );
    }

    #[test]
    fn refs_inside_example_body_are_resolved() {
        let resolved = resolve_lowered("#h1[Target]\n\n#example[See @target]");
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
    }

    #[test]
    fn unresolved_ref_inside_example_body_is_reported() {
        let resolved = resolve_lowered("#example[See @nowhere]");
        assert!(
            resolved
                .errors
                .iter()
                .any(|e| e.message.contains("@nowhere"))
        );
    }

    #[test]
    fn headings_inside_example_are_registered() {
        let resolved = resolve_lowered("#example(label: ex)[\n#h2[Inner heading]\n]");
        assert!(
            resolved
                .symbol_table
                .contains_key(&ast::NodeId::new("inner-heading"))
        );
        assert!(resolved.symbol_table.contains_key(&ast::NodeId::new("ex")));
    }

    #[test]
    fn example_nested_in_another_environment_is_registered() {
        let resolved =
            resolve_lowered("#definition(label: outer)[\n#example(label: inner)[body]\n]");
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
        assert!(
            resolved
                .symbol_table
                .contains_key(&ast::NodeId::new("outer"))
        );
        assert!(
            resolved
                .symbol_table
                .contains_key(&ast::NodeId::new("inner"))
        );
    }

    #[test]
    fn example_without_label_gets_a_fallback_label() {
        // Pinned loosely: exactly one symbol. Tighten once the fallback policy
        // (title slug vs. body slug vs. generated id) is settled.
        let resolved = resolve_lowered(r#"#example(title: "Fibonacci")[body]"#);
        assert!(resolved.is_ok(), "errors: {:?}", resolved.errors);
        assert_eq!(resolved.symbol_table.len(), 1);
    }
}
