use std::collections::HashMap;
use std::fmt;

// ═════════════════════════════════════════════════════════════════════════════
// CLI argument parsing + routing
// ═════════════════════════════════════════════════════════════════════════════
//
// This module parses `std::env::args()`-style input into structured commands
// and routes them to handlers. It supports:
//
//   - Positional arguments:        myapp build src/main.rs
//   - Boolean flags:               myapp build --release / -r
//   - Options (flags with values): myapp build -o out.bin  /  --out=out.bin
//   - Nested subcommands:          myapp db migrate --dry-run
//
// It's deliberately dependency-free (no clap/structopt) so it can sit next to
// `lexer.rs` / `parser.rs` without pulling in extra crates, and follows the
// same conventions used elsewhere in this codebase: a `*Error` struct with a
// `message: String` and a `new()` constructor, doc comments above non-trivial
// methods, and tests in a `#[cfg(test)]` module at the bottom.

// ═════════════════════════════════════════════════════════════════════════════
// Errors
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug)]
pub struct CliError {
    pub message: String,
}

impl CliError {
    pub fn new(msg: impl Into<String>) -> Self {
        CliError { message: msg.into() }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Arg specification
// ═════════════════════════════════════════════════════════════════════════════
// A `Command` declares what it accepts so the parser knows, e.g., whether
// `-o` is a boolean flag or an option expecting a following value. Without
// this the parser can't tell `-o foo` (option `o` = "foo") apart from
// `-o foo` meaning (flag `o` set, positional "foo").

/// Specification for a single flag/option a command accepts.
///
/// `long` is the `--name` form, `short` is the optional single-character
/// `-n` form. If `takes_value` is true, the next token (or the part after
/// `=`) is consumed as this option's value; otherwise it's a boolean flag.
#[derive(Debug, Clone)]
pub struct OptSpec {
    pub long: String,
    pub short: Option<char>,
    pub takes_value: bool,
    pub help: String,
}

impl OptSpec {
    /// Build the spec for a boolean switch — present or absent, no value.
    ///
    /// `long` is the `--name` form (passed without the leading `--`); `short`
    /// is an optional single-character alias (e.g. `Some('v')` for `-v`).
    /// `help` is shown by [`Router::help`].
    ///
    /// Once registered via [`Command::arg`] / [`Router::arg`], the parser
    /// recognizes `--name` or `-c` on the command line and records it in
    /// [`ParsedCommand::flags`], readable with [`ParsedCommand::has_flag`].
    /// Bundling also applies: `-rv` is equivalent to `-r -v` as long as
    /// every char but the last is itself a flag (not a value-taking option).
    ///
    /// # Example
    /// ```
    /// # use crate::args::OptSpec;
    /// let spec = OptSpec::flag("verbose", Some('v'), "enable verbose output");
    /// assert!(!spec.takes_value);
    /// ```
    pub fn flag(long: impl Into<String>, short: Option<char>, help: impl Into<String>) -> Self {
        OptSpec { long: long.into(), short, takes_value: false, help: help.into() }
    }

    /// Build the spec for an option that expects a following value.
    ///
    /// `long` and `short` work as in [`OptSpec::flag`]. The value may be
    /// supplied as `--name=value`, `--name value`, `-cvalue`, or `-c value`.
    /// Once registered, the parser stores the captured value in
    /// [`ParsedCommand::options`], readable with [`ParsedCommand::get_option`].
    ///
    /// # Example
    /// ```
    /// # use crate::args::OptSpec;
    /// let spec = OptSpec::option("format", Some('f'), "output format");
    /// assert!(spec.takes_value);
    /// ```
    pub fn option(long: impl Into<String>, short: Option<char>, help: impl Into<String>) -> Self {
        OptSpec { long: long.into(), short, takes_value: true, help: help.into() }
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Parsed result
// ═════════════════════════════════════════════════════════════════════════════

/// The result of parsing one command invocation.
///
/// `path` records which subcommand chain was matched (e.g. `["db", "migrate"]`)
/// so a generic handler can know what it was called as.
#[derive(Debug, Default, Clone)]
pub struct ParsedCommand {
    pub path: Vec<String>,
    pub flags: HashMap<String, bool>,
    pub options: HashMap<String, String>,
    pub positionals: Vec<String>,
}

impl ParsedCommand {
    pub fn has_flag(&self, name: &str) -> bool {
        self.flags.get(name).copied().unwrap_or(false)
    }

    pub fn get_option(&self, name: &str) -> Option<&str> {
        self.options.get(name).map(|s| s.as_str())
    }

    pub fn positional(&self, index: usize) -> Option<&str> {
        self.positionals.get(index).map(|s| s.as_str())
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Low-level token parser
// ═════════════════════════════════════════════════════════════════════════════
// Parses a flat slice of raw CLI tokens against a given list of OptSpecs.
// This does NOT know about subcommands; the Router walks the subcommand
// tree first and hands the remaining tail of args to this function.

/// Parse `args` against `specs`. A bare `--` ends option parsing; everything
/// after it is treated as positional, even if it looks like a flag.
fn parse_args(args: &[String], specs: &[OptSpec]) -> Result<ParsedCommand, CliError> {
    let mut result = ParsedCommand::default();
    let mut i = 0;
    let mut positional_only = false;

    while i < args.len() {
        let arg = &args[i];

        if positional_only {
            result.positionals.push(arg.clone());
            i += 1;
            continue;
        }

        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }

        if let Some(rest) = arg.strip_prefix("--") {
            // Long form. Supports `--name=value` and `--name value`.
            let (name, inline_value) = match rest.split_once('=') {
                Some((n, v)) => (n.to_string(), Some(v.to_string())),
                None => (rest.to_string(), None),
            };

            let spec = specs
                .iter()
                .find(|s| s.long == name)
                .ok_or_else(|| CliError::new(format!("unknown option '--{}'", name)))?;

            if spec.takes_value {
                let value = if let Some(v) = inline_value {
                    v
                } else {
                    i += 1;
                    args.get(i)
                        .cloned()
                        .ok_or_else(|| CliError::new(format!("option '--{}' expects a value", name)))?
                };
                result.options.insert(spec.long.clone(), value);
            } else {
                if inline_value.is_some() {
                    return Err(CliError::new(format!("flag '--{}' does not take a value", name)));
                }
                result.flags.insert(spec.long.clone(), true);
            }
            i += 1;
            continue;
        }

        if let Some(rest) = arg.strip_prefix('-') {
            if rest.is_empty() {
                // A lone "-" is treated as a positional (common convention for stdin).
                result.positionals.push(arg.clone());
                i += 1;
                continue;
            }

            // Short form. Supports `-ovalue`, `-o value`, and bundled boolean
            // flags like `-rv` (equivalent to `-r -v`), where only the LAST
            // short flag in a bundle may take a value.
            let chars: Vec<char> = rest.chars().collect();
            let mut j = 0;
            while j < chars.len() {
                let c = chars[j];
                let spec = specs
                    .iter()
                    .find(|s| s.short == Some(c))
                    .ok_or_else(|| CliError::new(format!("unknown option '-{}'", c)))?;

                if spec.takes_value {
                    let remainder: String = chars[j + 1..].iter().collect();
                    let value = if !remainder.is_empty() {
                        remainder
                    } else {
                        i += 1;
                        args.get(i).cloned().ok_or_else(|| {
                            CliError::new(format!("option '-{}' expects a value", c))
                        })?
                    };
                    result.options.insert(spec.long.clone(), value);
                    break; // value-taking short opt consumes the rest of the bundle
                } else {
                    result.flags.insert(spec.long.clone(), true);
                    j += 1;
                }
            }
            i += 1;
            continue;
        }

        // Plain token → positional
        result.positionals.push(arg.clone());
        i += 1;
    }

    Ok(result)
}

// ═════════════════════════════════════════════════════════════════════════════
// Router
// ═════════════════════════════════════════════════════════════════════════════
// Commands form a tree: each Command may have its own OptSpecs, an optional
// handler, and a set of named subcommands. `Router::dispatch` walks the tree
// following positional tokens, then parses the remaining tail against the
// resolved command's specs, then (if registered) calls its handler.

type Handler = Box<dyn Fn(&ParsedCommand) -> Result<(), CliError>>;

pub struct Command {
    name: String,
    about: String,
    specs: Vec<OptSpec>,
    subcommands: HashMap<String, Command>,
    handler: Option<Handler>,
}

impl Command {
    pub fn new(name: impl Into<String>) -> Self {
        Command {
            name: name.into(),
            about: String::new(),
            specs: Vec::new(),
            subcommands: HashMap::new(),
            handler: None,
        }
    }

    pub fn about(mut self, text: impl Into<String>) -> Self {
        self.about = text.into();
        self
    }

    /// Register a single [`OptSpec`] on this command.
    ///
    /// Specs declared on a [`Router`]'s root (via [`Router::arg`], which
    /// delegates here) act as *global* options: they're inherited by every
    /// subcommand and may appear either before or after the subcommand name
    /// on the command line. Specs declared directly on a [`Command`] are
    /// local to it (and shadow an inherited spec of the same `long` name —
    /// see [`Command::resolve`]).
    pub fn arg(mut self, spec: OptSpec) -> Self {
        self.specs.push(spec);
        self
    }

    #[allow(dead_code)]
    pub fn args(mut self, specs: impl IntoIterator<Item = OptSpec>) -> Self {
        self.specs.extend(specs);
        self
    }

    pub fn subcommand(mut self, cmd: Command) -> Self {
        self.subcommands.insert(cmd.name.clone(), cmd);
        self
    }

    /// Attach a handler that runs automatically when this command (and not
    /// one of its subcommands) is the one ultimately resolved by dispatch.
    pub fn handler<F>(mut self, f: F) -> Self
    where
        F: Fn(&ParsedCommand) -> Result<(), CliError> + 'static,
    {
        self.handler = Some(Box::new(f));
        self
    }

    /// Scans `args` for the first token that is a bare positional (i.e. not
    /// itself a flag/option, and not consumed as the *value* of a preceding
    /// option) and names one of `self`'s subcommands. Returns its index in
    /// `args` and the matched `Command`, or `None` if no such token exists.
    ///
    /// This mirrors `parse_args`'s notion of which tokens are "values" so
    /// that e.g. `-o build` does not mistake the option's value for a
    /// subcommand named "build".
    fn find_subcommand_token(&self, args: &[String]) -> Option<(usize, &Command)> {
        let mut i = 0;
        while i < args.len() {
            let arg = &args[i];

            if arg == "--" {
                return None; // everything after is positional, no subcommand possible
            }

            if let Some(rest) = arg.strip_prefix("--") {
                let name = rest.split('=').next().unwrap_or(rest);
                let has_inline_value = rest.contains('=');
                let takes_value = self.specs.iter().any(|s| s.long == name && s.takes_value);
                if takes_value && !has_inline_value {
                    i += 2; // skip the option and its separate-token value
                } else {
                    i += 1;
                }
                continue;
            }

            if let Some(rest) = arg.strip_prefix('-') {
                if rest.is_empty() {
                    return None; // lone "-" is a positional, not a subcommand
                }
                // If the bundle ends in a value-taking short opt with no
                // inline remainder, its value is the next token.
                let chars: Vec<char> = rest.chars().collect();
                let mut consumes_next = false;
                let mut j = 0;
                while j < chars.len() {
                    let c = chars[j];
                    if let Some(spec) = self.specs.iter().find(|s| s.short == Some(c)) {
                        if spec.takes_value {
                            consumes_next = chars[j + 1..].is_empty();
                            break;
                        }
                    }
                    j += 1;
                }
                i += if consumes_next { 2 } else { 1 };
                continue;
            }

            // Bare positional token.
            return self.subcommands.get(arg).map(|sub| (i, sub));
        }
        None
    }

    /// Walks `args`, descending into subcommands while the next token names
    /// one, then parses the remaining tail against the resolved command's
    /// own specs plus every ancestor's specs ("global" options like
    /// `--verbose` declared on the root stay usable after a subcommand:
    /// `myapp build --verbose` as well as `myapp --verbose build`).
    /// Returns the resolved command's path, its ParsedCommand, and a
    /// reference to its handler (if any).
    fn resolve<'a>(
        &'a self,
        args: &[String],
        path: &mut Vec<String>,
        inherited: &mut Vec<OptSpec>,
    ) -> Result<(&'a Command, ParsedCommand), CliError> {
        // Try to descend: scan past any leading flags/options (which may
        // belong to this level) to find the first positional-looking token;
        // if it names a subcommand, recurse into it instead of treating
        // these args as belonging to `self`.
        if let Some((sub_idx, sub)) = self.find_subcommand_token(args) {
            path.push(sub.name.clone());
            inherited.extend(self.specs.iter().cloned());
            // Everything before the subcommand name is parsed as belonging
            // to *this* level and merged in below; everything after is the
            // subcommand's own tail.
            let (head, tail) = (&args[..sub_idx], &args[sub_idx + 1..]);
            let mut combined = self.specs.clone();
            for spec in inherited.iter() {
                if !combined.iter().any(|s| s.long == spec.long) {
                    combined.push(spec.clone());
                }
            }
            let head_parsed = parse_args(head, &combined)?;

            let (cmd, mut parsed) = sub.resolve(tail, path, inherited)?;
            // Merge flags/options collected before the subcommand name into
            // the final result (subcommand's own values win on conflict).
            for (k, v) in head_parsed.flags {
                parsed.flags.entry(k).or_insert(v);
            }
            for (k, v) in head_parsed.options {
                parsed.options.entry(k).or_insert(v);
            }
            return Ok((cmd, parsed));
        }

        // Combine this command's own specs with everything inherited from
        // ancestors. A child's spec shadows an ancestor's of the same long
        // name, so subcommands can locally override global options.
        let mut combined = self.specs.clone();
        for spec in inherited.iter() {
            if !combined.iter().any(|s| s.long == spec.long) {
                combined.push(spec.clone());
            }
        }

        let mut parsed = parse_args(args, &combined)?;
        parsed.path = path.clone();
        Ok((self, parsed))
    }
}

pub struct Router {
    root: Command,
}

impl Router {
    pub fn new(program_name: impl Into<String>) -> Self {
        Router { root: Command::new(program_name) }
    }

    /// Register a global [`OptSpec`] on the router's root command. See
    /// [`Command::arg`] for what "global" means in practice.
    pub fn arg(mut self, spec: OptSpec) -> Self {
        self.root = self.root.arg(spec);
        self
    }

    pub fn command(mut self, cmd: Command) -> Self {
        self.root = self.root.subcommand(cmd);
        self
    }

    pub fn handler<F>(mut self, f: F) -> Self
    where
        F: Fn(&ParsedCommand) -> Result<(), CliError> + 'static,
    {
        self.root = self.root.handler(f);
        self
    }

    /// Parse `args` (NOT including the program name — typically
    /// `std::env::args().skip(1).collect::<Vec<_>>()`) into a ParsedCommand,
    /// without invoking any handler. Useful when the caller wants to inspect
    /// or test the result directly.
    
    pub fn parse(&self, args: &[String]) -> Result<ParsedCommand, CliError> {
        let mut path = vec![self.root.name.clone()];
        let mut inherited = Vec::new();
        let (_, parsed) = self.root.resolve(args, &mut path, &mut inherited)?;
        Ok(parsed)
    }

    /// Parse `args` and, if the resolved command has a registered handler,
    /// call it. Returns the ParsedCommand either way so callers can inspect
    /// it even when no handler ran.
    pub fn dispatch(&self, args: &[String]) -> Result<ParsedCommand, CliError> {
        let mut path = vec![self.root.name.clone()];
        let mut inherited = Vec::new();
        let (cmd, parsed) = self.root.resolve(args, &mut path, &mut inherited)?;
        if let Some(handler) = &cmd.handler {
            handler(&parsed)?;
        }
        Ok(parsed)
    }

    /// Print a simple usage tree. Handy for `--help` wiring.
    pub fn help(&self) -> String {
        let mut out = String::new();
        Self::help_for(&self.root, 0, &mut out);
        out
    }

    fn help_for(cmd: &Command, depth: usize, out: &mut String) {
        let indent = "  ".repeat(depth);
        if cmd.about.is_empty() {
            out.push_str(&format!("{}{}\n", indent, cmd.name));
        } else {
            out.push_str(&format!("{}{} — {}\n", indent, cmd.name, cmd.about));
        }
        for spec in &cmd.specs {
            let short = spec.short.map(|c| format!("-{}, ", c)).unwrap_or_default();
            out.push_str(&format!(
                "{}    {}--{}{}  {}\n",
                indent,
                short,
                spec.long,
                if spec.takes_value { " <value>" } else { "" },
                spec.help
            ));
        }
        let mut names: Vec<&String> = cmd.subcommands.keys().collect();
        names.sort();
        for name in names {
            Self::help_for(&cmd.subcommands[name], depth + 1, out);
        }
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Convenience entry point
// ═════════════════════════════════════════════════════════════════════════════

/// Build args the way `main()` typically would: skip the binary path.
pub fn args_from_env() -> Vec<String> {
    std::env::args().skip(1).collect()
}


// ═════════════════════════════════════════════════════════════════════════════
// Tests
// ═════════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_long_flag() {
        let specs = vec![OptSpec::flag("release", Some('r'), "")];
        let parsed = parse_args(&args(&["--release"]), &specs).unwrap();
        assert!(parsed.has_flag("release"));
    }

    #[test]
    fn test_long_option_with_equals() {
        let specs = vec![OptSpec::option("out", Some('o'), "")];
        let parsed = parse_args(&args(&["--out=result.tex"]), &specs).unwrap();
        assert_eq!(parsed.get_option("out"), Some("result.tex"));
    }

    #[test]
    fn test_long_option_with_space() {
        let specs = vec![OptSpec::option("out", Some('o'), "")];
        let parsed = parse_args(&args(&["--out", "result.tex"]), &specs).unwrap();
        assert_eq!(parsed.get_option("out"), Some("result.tex"));
    }

    #[test]
    fn test_short_option_attached() {
        let specs = vec![OptSpec::option("out", Some('o'), "")];
        let parsed = parse_args(&args(&["-oresult.tex"]), &specs).unwrap();
        assert_eq!(parsed.get_option("out"), Some("result.tex"));
    }

    #[test]
    fn test_bundled_short_flags() {
        let specs = vec![
            OptSpec::flag("release", Some('r'), ""),
            OptSpec::flag("verbose", Some('v'), ""),
            OptSpec::option("out", Some('o'), ""),
        ];
        let parsed = parse_args(&args(&["-rvo", "out.tex"]), &specs).unwrap();
        assert!(parsed.has_flag("release"));
        assert!(parsed.has_flag("verbose"));
        assert_eq!(parsed.get_option("out"), Some("out.tex"));
    }

    #[test]
    fn test_positionals() {
        let specs = vec![OptSpec::flag("release", Some('r'), "")];
        let parsed = parse_args(&args(&["intro.typ", "--release", "setup.typ"]), &specs).unwrap();
        assert_eq!(parsed.positionals, vec!["intro.typ", "setup.typ"]);
        assert!(parsed.has_flag("release"));
    }

    #[test]
    fn test_double_dash_stops_flag_parsing() {
        let specs = vec![OptSpec::flag("release", Some('r'), "")];
        let parsed = parse_args(&args(&["--", "--release", "-x"]), &specs).unwrap();
        assert_eq!(parsed.positionals, vec!["--release", "-x"]);
        assert!(!parsed.has_flag("release"));
    }

    #[test]
    fn test_unknown_long_option_errors() {
        let specs: Vec<OptSpec> = vec![];
        let err = parse_args(&args(&["--bogus"]), &specs).unwrap_err();
        assert!(err.message.contains("bogus"));
    }

    #[test]
    fn test_option_missing_value_errors() {
        let specs = vec![OptSpec::option("out", Some('o'), "")];
        let err = parse_args(&args(&["--out"]), &specs).unwrap_err();
        assert!(err.message.contains("expects a value"));
    }

    #[test]
    fn test_router_subcommand_dispatch() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let called = Rc::new(RefCell::new(false));
        let called_clone = called.clone();

        let router = Router::new("docc").command(
            Command::new("build")
                .arg(OptSpec::option("out", Some('o'), ""))
                .arg(OptSpec::flag("release", Some('r'), ""))
                .handler(move |cmd| {
                    *called_clone.borrow_mut() = true;
                    assert_eq!(cmd.get_option("out"), Some("a.tex"));
                    assert!(cmd.has_flag("release"));
                    assert_eq!(cmd.positionals, vec!["intro.typ"]);
                    Ok(())
                }),
        );

        let result = router
            .dispatch(&args(&["build", "intro.typ", "-r", "-o", "a.tex"]))
            .unwrap();

        assert!(*called.borrow());
        assert_eq!(result.path, vec!["docc", "build"]);
    }

    #[test]
    fn test_router_nested_subcommand() {
        let router = Router::new("docc").command(
            Command::new("db").subcommand(
                Command::new("migrate")
                    .arg(OptSpec::flag("dry-run", None, ""))
                    .handler(|cmd| {
                        assert!(cmd.has_flag("dry-run"));
                        Ok(())
                    }),
            ),
        );

        let result = router.dispatch(&args(&["db", "migrate", "--dry-run"])).unwrap();
        assert_eq!(result.path, vec!["docc", "db", "migrate"]);
    }

    #[test]
    fn test_router_parse_without_handler() {
        let router = Router::new("docc").command(Command::new("build").arg(OptSpec::option(
            "target",
            Some('t'),
            "",
        )));

        let parsed = router.parse(&args(&["build", "-t", "latex"])).unwrap();
        assert_eq!(parsed.get_option("target"), Some("latex"));
        assert_eq!(parsed.path, vec!["docc", "build"]);
    }

    #[test]
    fn test_unmatched_token_falls_back_to_positional_not_subcommand() {
        // "intro.typ" doesn't name a subcommand of root, so root's own
        // (empty) spec set parses it — no subcommands exist here, so it's
        // simply treated as a positional on the root command.
        let router = Router::new("docc");
        let parsed = router.parse(&args(&["intro.typ"])).unwrap();
        assert_eq!(parsed.positionals, vec!["intro.typ"]);
        assert_eq!(parsed.path, vec!["docc"]);
    }

    #[test]
    fn test_global_flag_inherited_after_subcommand() {
        // --verbose is declared on the root only, but should still work
        // when it appears after the subcommand name, like `git --verbose`
        // style tools that put global flags wherever.
        let router = Router::new("docc")
            .arg(OptSpec::flag("verbose", Some('v'), "be verbose"))
            .command(Command::new("build").arg(OptSpec::flag("release", Some('r'), "")));

        let parsed = router.parse(&args(&["build", "--verbose", "--release"])).unwrap();
        assert!(parsed.has_flag("verbose"));
        assert!(parsed.has_flag("release"));
    }

    #[test]
    fn test_global_flag_before_subcommand_name() {
        let router = Router::new("docc")
            .arg(OptSpec::flag("verbose", Some('v'), "be verbose"))
            .command(Command::new("build").arg(OptSpec::flag("release", Some('r'), "")));

        let parsed = router.parse(&args(&["--verbose", "build", "--release"])).unwrap();
        assert!(parsed.has_flag("verbose"));
        assert!(parsed.has_flag("release"));
        assert_eq!(parsed.path, vec!["docc", "build"]);
    }

    #[test]
    fn test_global_option_value_not_confused_with_subcommand_name() {
        // root has a global option `-o` whose value happens to equal a
        // subcommand's name; that value must not be misread as a command.
        let router = Router::new("docc")
            .arg(OptSpec::option("output", Some('o'), ""))
            .command(Command::new("build"));

        let parsed = router.parse(&args(&["-o", "build", "build"])).unwrap();
        assert_eq!(parsed.get_option("output"), Some("build"));
        assert_eq!(parsed.path, vec!["docc", "build"]);
    }

    #[test]
    fn test_child_spec_shadows_global_of_same_name() {
        // Both root and `build` declare `--out`; the child's declaration
        // (and the value supplied at the child level) should win.
        let router = Router::new("docc")
            .arg(OptSpec::option("out", Some('o'), "root out"))
            .command(Command::new("build").arg(OptSpec::option("out", Some('o'), "build out")));

        let parsed = router.parse(&args(&["build", "-o", "result.tex"])).unwrap();
        assert_eq!(parsed.get_option("out"), Some("result.tex"));
    }

    #[test]
    fn test_global_flag_inherited_through_nested_subcommands() {
        let router = Router::new("docc")
            .arg(OptSpec::flag("verbose", Some('v'), ""))
            .command(Command::new("db").subcommand(Command::new("migrate")));

        let parsed = router.parse(&args(&["db", "migrate", "--verbose"])).unwrap();
        assert!(parsed.has_flag("verbose"));
        assert_eq!(parsed.path, vec!["docc", "db", "migrate"]);
    }
}