// ── Small arg-lookup helpers ──────────────────────────────────────────────
// Kept local to this module rather than added as methods on FuncCall/Arg
// since "find a named arg of a given type" is lowering-specific; other
// callers (parser.rs's own label lookup in parse_heading) do the equivalent
// find_map inline today rather than sharing a helper, so this follows that
// existing convention instead of introducing a new shared abstraction.

use crate::ast::{self, NodeId};
use std::collections::HashSet;
use std::num::TryFromIntError;

pub fn find_uint_arg(args: &[ast::Arg], key: &str) -> Result<Option<usize>, TryFromIntError> {
    args.iter()
        .find_map(|a| match a {
            ast::Arg::Named {
                key: k,
                value: ast::Value::Int(n),
            } if k == key => Some(n),
            _ => None,
        })
        .map(|n| (*n).try_into())
        .transpose()
}

pub fn find_int_arg<'a>(args: &'a [ast::Arg], key: &str) -> Option<&'a i64> {
    args.iter().find_map(|a| match a {
        ast::Arg::Named {
            key: k,
            value: ast::Value::Int(n),
        } if k == key => Some(n),
        _ => None,
    })
}

pub fn find_bool_arg(args: &[ast::Arg], key: &str) -> Option<bool> {
    args.iter().find_map(|a| match a {
        ast::Arg::Named {
            key: k,
            value: ast::Value::Bool(b),
        } if k == key => Some(*b),
        _ => None,
    })
}

pub fn find_ident_arg(args: &[ast::Arg], key: &str) -> Option<NodeId> {
    args.iter().find_map(|a| match a {
        ast::Arg::Named {
            key: k,
            value: ast::Value::Ident(s),
        } if k == key => Some(s.clone()),
        _ => None,
    })
}

pub fn find_str_arg(args: &[ast::Arg], key: &str) -> Option<String> {
    args.iter().find_map(|a| match a {
        ast::Arg::Named {
            key: k,
            value: ast::Value::Str(s),
        } if k == key => Some(s.clone()),
        _ => None,
    })
}

// ── Strict arg helpers (used by #plot and its children) ──────────────────

pub fn named<'a>(args: &'a [ast::Arg], key: &str) -> Option<&'a ast::Value> {
    args.iter().find_map(|a| match a {
        ast::Arg::Named { key: k, value } if k == key => Some(value),
        _ => None,
    })
}

/// Rejects positional args, unknown keys and duplicate keys.
pub fn check_args(ctx: &str, args: &[ast::Arg], allowed: &[&str]) -> Result<(), ast::ParseError> {
    let mut seen: HashSet<&str> = HashSet::new();
    for a in args {
        match a {
            ast::Arg::Named { key, .. } => {
                if !allowed.contains(&key.as_str()) {
                    return Err(ast::ParseError::new(format!(
                        "{ctx}: unknown argument '{key}' (allowed: {})",
                        allowed.join(", ")
                    )));
                }
                if !seen.insert(key.as_str()) {
                    return Err(ast::ParseError::new(format!(
                        "{ctx}: argument '{key}' given more than once"
                    )));
                }
            }
            _ => {
                return Err(ast::ParseError::new(format!(
                    "{ctx} takes only named arguments"
                )));
            }
        }
    }
    Ok(())
}

// These helpers should be merged with the find* helpers
pub fn arg_f64(ctx: &str, args: &[ast::Arg], key: &str) -> Result<Option<f64>, ast::ParseError> {
    match named(args, key) {
        None => Ok(None),
        Some(ast::Value::Int(n)) => Ok(Some(*n as f64)),
        Some(ast::Value::Float(f)) if f.is_finite() => Ok(Some(*f)),
        Some(_) => Err(ast::ParseError::new(format!(
            "{ctx}: '{key}' must be a finite number"
        ))),
    }
}

pub fn arg_str(ctx: &str, args: &[ast::Arg], key: &str) -> Result<Option<String>, ast::ParseError> {
    match named(args, key) {
        None => Ok(None),
        Some(ast::Value::Str(s)) => Ok(Some(s.clone())),
        Some(_) => Err(ast::ParseError::new(format!(
            "{ctx}: '{key}' must be a quoted string"
        ))),
    }
}

pub fn arg_bool(ctx: &str, args: &[ast::Arg], key: &str) -> Result<Option<bool>, ast::ParseError> {
    match named(args, key) {
        None => Ok(None),
        Some(ast::Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(ast::ParseError::new(format!(
            "{ctx}: '{key}' must be true or false"
        ))),
    }
}

pub fn arg_ident(
    ctx: &str,
    args: &[ast::Arg],
    key: &str,
) -> Result<Option<NodeId>, ast::ParseError> {
    match named(args, key) {
        None => Ok(None),
        Some(ast::Value::Ident(id)) => Ok(Some(id.clone())),
        Some(_) => Err(ast::ParseError::new(format!(
            "{ctx}: '{key}' must be a bare identifier"
        ))),
    }
}

/// A bare identifier *or* a quoted string (`color: blue` / `color: "#ff0000"`).
pub fn arg_word(
    ctx: &str,
    args: &[ast::Arg],
    key: &str,
) -> Result<Option<String>, ast::ParseError> {
    match named(args, key) {
        None => Ok(None),
        Some(ast::Value::Ident(id)) => Ok(Some(id.0.clone())),
        Some(ast::Value::Str(s)) => Ok(Some(s.clone())),
        Some(_) => Err(ast::ParseError::new(format!(
            "{ctx}: '{key}' must be a word or a quoted string"
        ))),
    }
}
