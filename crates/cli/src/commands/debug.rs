use parser::ast::DocDBError;

use crate::commands::args::{CliError, Command, OptSpec, ParsedCommand};
use std::path::Path;
use std::fs;

pub fn command() -> Command {
    Command::new("debug")
        .about("compile a document database file into a debug view (tokens/AST)")
        .arg(OptSpec::option(
            "operation",
            Some('t'),
            "the type of debugging output: tokens | html [default: html]",
        ))
        .arg(OptSpec::option(
            "out",
            Some('f'),
            "output file path [default: stdout for `tokens`, ./debug.html for `html`]",
        ))
        .handler(run_debug)
}

fn run_debug(cmd: &ParsedCommand) -> Result<(), CliError> {
    let path_str = cmd.positional(0).ok_or_else(|| CliError {
        message: "debug requires a file path, e.g. `docdb debug documents/file.db`".into(),
    })?;

    let path = Path::new(path_str);

    let source = match fs::read_to_string(path) {
        Ok(res) => res,
        Err(e) => return Err(CliError { message: format!("File loading at {} failed: {} ", path_str, e) }),
    };

    let tokens = match parser::lexer::tokenize(&source) {
        Ok(result) => result,
        Err(error) => return Err(CliError { message: format!("An error occured during tokenization: {}", error.message) }),
    };

    let operation = cmd.get_option("operation").unwrap_or("html");

    match operation {
        "tokens" | "tokenize" => run_debug_tokens(cmd, &tokens),
        "html" => run_debug_html(cmd, path_str, &source, &tokens),
        other => Err(CliError { message: format!("unknown debug operation '{}': expected 'tokens' or 'html'", other) }),
    }
}

// ── operation: tokens ──────────────────────────────────────────────────────

fn run_debug_tokens(cmd: &ParsedCommand, tokens: &[parser::lexer::Token]) -> Result<(), CliError> {
    let dump: String = tokens
        .iter()
        .enumerate()
        .map(|(i, t)| format!("{:>4}  {:?}\n", i, t))
        .collect();

    match cmd.get_option("out") {
        Some(out_path) => {
            fs::write(out_path, dump)
                .map_err(|e| CliError { message: format!("failed writing to {}: {}", out_path, e) })?;
            println!("wrote token dump to {}", out_path);
        }
        None => print!("{}", dump),
    }

    Ok(())
}

// ── operation: html ─────────────────────────────────────────────────────────

/// What went wrong, at whichever stage it happened. Kept as one enum so
/// `build_debug_html` only has to reason about "is there a hard error" vs.
/// "are there soft errors" once, instead of threading two separate
/// Option<String>/Vec<Value> params around.
enum CompileOutcome {
    /// Parsing failed outright — no tree to show at all.
    ParseFailed(String),
    /// Parsed and resolved. `errors` is whatever ResolvedDocument.errors
    /// serialized to (may be empty) — these are soft/semantic problems
    /// (e.g. unresolved @refs) that don't stop the tree from rendering.
    Resolved {
        tree: serde_json::Value,
        errors: Vec<serde_json::Value>,
    },
}

fn run_debug_html(
    cmd: &ParsedCommand,
    source_path: &str,
    source: &str,
    tokens: &[parser::lexer::Token],
) -> Result<(), CliError> {
    let outcome = match parser::parser::parse(source) {
        Err(e) => CompileOutcome::ParseFailed(e.message),
        Ok(doc) => {
            let doc = match parser::lower::lower_document(doc) {
                Ok(d) => d,
                Err(e) => return Err(CliError { message: format!("failed to lower the document: {}", e.get_printable_message()) }),
                
            };
            let resolved = parser::semantic::resolve(doc);
            let json_str = generators::json::JsonGen::new().generate_pretty(&resolved);
            match serde_json::from_str::<serde_json::Value>(&json_str) {
                Ok(mut v) => {
                    // Pull "errors" out of the tree JSON rather than leaving
                    // it nested, so it gets its own panel instead of showing
                    // up as just another collapsible branch in the AST view.
                    let errors = v
                        .get_mut("errors")
                        .map(|e| e.take())
                        .and_then(|e| e.as_array().cloned())
                        .unwrap_or_default();
                    CompileOutcome::Resolved { tree: v, errors }
                }
                Err(e) => CompileOutcome::ParseFailed(format!(
                    "internal error serialising resolved document: {}", e
                )),
            }
        }
    };

    let html = build_debug_html(source_path, source, tokens, &outcome);

    let out_path = cmd.get_option("out").map(|s| s.to_string()).unwrap_or_else(|| "debug.html".to_string());
    fs::write(&out_path, html)
        .map_err(|e| CliError { message: format!("failed writing to {}: {}", out_path, e) })?;

    println!("wrote debug view to {}", out_path);
    Ok(())
}

fn build_debug_html(
    source_path: &str,
    source: &str,
    tokens: &[parser::lexer::Token],
    outcome: &CompileOutcome,
) -> String {
    let token_rows: String = tokens
        .iter()
        .enumerate()
        .map(|(i, t)| {
            format!(
                "<tr><td class=\"idx\">{}</td><td class=\"tok\">{}</td></tr>",
                i,
                html_escape(&format!("{:?}", t))
            )
        })
        .collect();

    let (tree_html, hard_error_banner, soft_errors_panel) = match outcome {
        CompileOutcome::ParseFailed(msg) => (
            String::from("<p class=\"muted\">No AST — fix the parse error to see the tree.</p>"),
            format!("<div class=\"error\"><strong>Parse error:</strong> {}</div>", html_escape(msg)),
            String::new(),
        ),
        CompileOutcome::Resolved { tree, errors } => (
            value_to_html(None, tree),
            String::new(),
            errors_to_html(errors),
        ),
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>docdb debug — {source_path}</title>
<style>
  :root {{
    --bg: #1e1e1e; --panel: #252526; --fg: #d4d4d4; --muted: #8a8a8a;
    --accent: #4fc3f7; --border: #3a3a3a; --err: #f48771; --warn: #dcdcaa;
  }}
  * {{ box-sizing: border-box; }}
  body {{
    margin: 0; background: var(--bg); color: var(--fg);
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 13px;
  }}
  header {{
    padding: 10px 16px; border-bottom: 1px solid var(--border);
    color: var(--accent); font-weight: bold;
    display: flex; align-items: center; justify-content: space-between;
  }}
  .badge {{
    font-size: 11px; padding: 2px 8px; border-radius: 10px; font-weight: normal;
  }}
  .badge.ok {{ background: #1f3a2c; color: #6ecf8e; }}
  .badge.warn {{ background: #3a331f; color: var(--warn); }}
  .badge.err {{ background: #442222; color: var(--err); }}
  .error {{
    margin: 10px 16px; padding: 8px 12px; background: #442222;
    border: 1px solid var(--err); color: var(--err); border-radius: 4px;
    white-space: pre-wrap;
  }}
  .grid {{
    display: grid;
    grid-template-columns: 1fr 1fr 1.4fr;
    gap: 1px; background: var(--border);
    height: calc(100vh - 46px);
  }}
  .panel {{ background: var(--panel); overflow: auto; padding: 10px; }}
  .panel h2 {{
    margin: 0 0 8px 0; font-size: 12px; text-transform: uppercase;
    letter-spacing: 0.05em; color: var(--muted);
  }}
  .panel h2 .count {{ color: var(--warn); }}
  pre.source {{ white-space: pre-wrap; margin: 0; line-height: 1.5; }}
  table {{ width: 100%; border-collapse: collapse; }}
  td {{ padding: 2px 6px; vertical-align: top; border-bottom: 1px solid #2d2d2d; }}
  td.idx {{ color: var(--muted); width: 2.5em; text-align: right; }}
  details {{ margin-left: 12px; }}
  details > summary {{ cursor: pointer; color: var(--accent); }}
  summary::marker {{ color: var(--muted); }}
  .leaf {{ margin-left: 12px; color: var(--fg); }}
  .leaf .key {{ color: #9cdcfe; }}
  .leaf .val {{ color: #ce9178; }}
  .muted {{ color: var(--muted); }}
  ul.errors {{ margin: 0; padding-left: 18px; }}
  ul.errors li {{ color: var(--warn); margin-bottom: 6px; }}
</style>
</head>
<body>
<header>
  docdb debug — {source_path}
  {status_badge}
</header>
{hard_error_banner}
<div class="grid">
  <div class="panel">
    <h2>Source</h2>
    <pre class="source">{source_escaped}</pre>
  </div>
  <div class="panel">
    <h2>Tokens ({token_count})</h2>
    <table>{token_rows}</table>
  </div>
  <div class="panel">
    <h2>Resolved tree{errors_heading_suffix}</h2>
    {soft_errors_panel}
    {tree_html}
  </div>
</div>
</body>
</html>"#,
        source_path = html_escape(source_path),
        status_badge = status_badge(outcome),
        hard_error_banner = hard_error_banner,
        source_escaped = html_escape(source),
        token_count = tokens.len(),
        token_rows = token_rows,
        errors_heading_suffix = match outcome {
            CompileOutcome::Resolved { errors, .. } if !errors.is_empty() =>
                format!(" — <span class=\"count\">{} error(s)</span>", errors.len()),
            _ => String::new(),
        },
        soft_errors_panel = soft_errors_panel,
        tree_html = tree_html,
    )
}

fn status_badge(outcome: &CompileOutcome) -> &'static str {
    match outcome {
        CompileOutcome::ParseFailed(_) => "<span class=\"badge err\">parse failed</span>",
        CompileOutcome::Resolved { errors, .. } if !errors.is_empty() =>
            "<span class=\"badge warn\">resolved with errors</span>",
        CompileOutcome::Resolved { .. } => "<span class=\"badge ok\">ok</span>",
    }
}

/// Renders ResolvedDocument.errors (already-serialized Values) as a plain
/// list. Kept separate from value_to_html/the AST tree since these are
/// meant to be scannable at a glance, not drilled into like the tree is.
fn errors_to_html(errors: &[serde_json::Value]) -> String {
    if errors.is_empty() {
        return String::new();
    }

    let items: String = errors
        .iter()
        .map(|e| {
            let text = e
                .get("message")
                .and_then(|m| m.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| e.to_string());
            format!("<li>{}</li>", html_escape(&text))
        })
        .collect();

    format!("<ul class=\"errors\">{}</ul>", items)
}

/// Renders any `serde_json::Value` as a nested `<details>` tree. Generic on
/// purpose: it doesn't special-case block/inline shapes, so it stays correct
/// as `JsonGen`'s output evolves instead of needing to be kept in sync with
/// `ast.rs` by hand.
fn value_to_html(key: Option<&str>, value: &serde_json::Value) -> String {
    use serde_json::Value;

    match value {
        Value::Object(map) => {
            let type_label = map.get("type").and_then(|t| t.as_str()).unwrap_or("object");
            let summary = match key {
                Some(k) => format!("{}: {}", k, type_label),
                None => type_label.to_string(),
            };
            let inner: String = map
                .iter()
                .filter(|(k, _)| *k != "type")
                .map(|(k, v)| value_to_html(Some(k), v))
                .collect();
            format!(
                "<details open><summary>{}</summary>{}</details>",
                html_escape(&summary),
                inner
            )
        }
        Value::Array(arr) => {
            let summary = match key {
                Some(k) => format!("{} [{}]", k, arr.len()),
                None => format!("[{}]", arr.len()),
            };
            let inner: String = arr
                .iter()
                .enumerate()
                .map(|(i, v)| value_to_html(Some(&i.to_string()), v))
                .collect();
            format!(
                "<details><summary>{}</summary>{}</details>",
                html_escape(&summary),
                inner
            )
        }
        other => {
            let text = match other {
                Value::String(s) => format!("\"{}\"", s),
                Value::Null => "null".to_string(),
                v => v.to_string(),
            };
            match key {
                Some(k) => format!(
                    "<div class=\"leaf\"><span class=\"key\">{}</span>: <span class=\"val\">{}</span></div>",
                    html_escape(k),
                    html_escape(&text)
                ),
                None => format!("<div class=\"leaf\">{}</div>", html_escape(&text)),
            }
        }
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}