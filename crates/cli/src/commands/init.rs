use std::io::{self, Write};
use std::path::PathBuf;

// NOTE on assumptions:
// `Command` / `OptSpec` / `ParsedCommand` / `CliError` are now confirmed
// against the real args.rs source you pasted:
//   - Command::new(name).about(..).arg(OptSpec).handler(fn)
//   - handler: Fn(&ParsedCommand) -> Result<(), CliError> + 'static
//   - ParsedCommand::has_flag(&str) -> bool
//   - ParsedCommand::get_option(&str) -> Option<&str>
//   - CliError { pub message: String }  (no From<String>/From<io::Error>,
//     and `new()` is private to args.rs, so we build it as a struct
//     literal here since `message` is a public field)

use crate::commands::args::{CliError, Command, OptSpec, ParsedCommand};

fn cli_err(msg: impl Into<String>) -> CliError {
    CliError { message: msg.into() }
}

// ─────────────────────────────────────────────────────────────────────────
// Small stdin helpers
// ─────────────────────────────────────────────────────────────────────────

/// Prompt on stdin, returning the trimmed input. `default` (if given) is
/// shown in the prompt and used when the user just presses enter.
fn prompt(message: &str, default: Option<&str>) -> io::Result<String> {
    match default {
        Some(d) => print!("{message} [{d}]: "),
        None => print!("{message}: "),
    }
    io::stdout().flush()?;

    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let trimmed = line.trim();

    if trimmed.is_empty() {
        Ok(default.unwrap_or("").to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

/// Prompt for a comma-separated list, e.g. book names.
fn prompt_list(message: &str) -> io::Result<Vec<String>> {
    let raw = prompt(message, Some(""))?;
    Ok(raw
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

/// Resolve a value that may come from a flag or needs to fall back to a
/// stdin prompt. `--non-interactive` (or any value already supplied)
/// skips the prompt entirely.
fn resolve_value(
    flag_value: Option<&str>,
    non_interactive: bool,
    prompt_message: &str,
    default: Option<&str>,
) -> io::Result<String> {
    if let Some(v) = flag_value {
        return Ok(v.to_string());
    }
    if non_interactive {
        return Ok(default.unwrap_or("").to_string());
    }
    prompt(prompt_message, default)
}

// ─────────────────────────────────────────────────────────────────────────
// init-project
// ─────────────────────────────────────────────────────────────────────────

pub fn init_project_command() -> Command {
    Command::new("init-project")
        .about("scaffold a new project (project.config.json + books/)")
        .arg(OptSpec::option("name", Some('n'), "project name"))
        .arg(OptSpec::option(
            "out",
            Some('o'),
            "directory to create the project in [default: ./<name>]",
        ))
        .arg(OptSpec::option(
            "books",
            Some('b'),
            "comma-separated list of book names to scaffold",
        ))
        .arg(OptSpec::flag(
            "non-interactive",
            Some('y'),
            "never prompt; fall back to defaults for anything not passed as a flag",
        ))
        .handler(run_init_project)
}

fn run_init_project(cmd: &ParsedCommand) -> Result<(), CliError> {
    let non_interactive = cmd.has_flag("non-interactive");

    let name = resolve_value(
        cmd.get_option("name"),
        non_interactive,
        "Project name",
        Some("my-project"),
    )
    .map_err(|e| cli_err(e.to_string()))?;

    let out_default = format!("./{name}");
    let out_str = resolve_value(
        cmd.get_option("out"),
        non_interactive,
        "Project directory",
        Some(&out_default),
    )
    .map_err(|e| cli_err(e.to_string()))?;
    let project_path = PathBuf::from(out_str);

    let books: Vec<String> = match cmd.get_option("books") {
        Some(v) => v
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        None if non_interactive => Vec::new(),
        None => prompt_list("Book names (comma-separated, blank for none)")
            .map_err(|e| cli_err(e.to_string()))?,
    };

    let config = project::loader::ProjectConfig::scaffold(&project_path, &name, &books)
        .map_err(|e| cli_err(format!("failed to scaffold project: {e}")))?;

    println!(
        "Created project '{}' at {} with {} book(s).",
        config.name,
        project_path.display(),
        config.books.len()
    );

    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────
// new-book
// ─────────────────────────────────────────────────────────────────────────

pub fn new_book_command() -> Command {
    Command::new("new-book")
        .about("add a new book to an existing project")
        .arg(OptSpec::option(
            "project",
            Some('p'),
            "path to the project root (containing project.config.json) [default: .]",
        ))
        .arg(OptSpec::option("name", Some('n'), "book name"))
        .arg(OptSpec::flag(
            "non-interactive",
            Some('y'),
            "never prompt; fall back to defaults for anything not passed as a flag",
        ))
        .handler(run_new_book)
}

fn run_new_book(cmd: &ParsedCommand) -> Result<(), CliError> {
    let non_interactive = cmd.has_flag("non-interactive");

    let project_root = resolve_value(
        cmd.get_option("project"),
        non_interactive,
        "Project path",
        Some("."),
    )
    .map_err(|e| cli_err(e.to_string()))?;
    let project_root = PathBuf::from(project_root);

    let mut config = project::loader::ProjectConfig::load(&project_root)
        .map_err(|e| cli_err(format!("could not load project at {}: {e}", project_root.display())))?;

    let name = resolve_value(cmd.get_option("name"), non_interactive, "Book name", None)
        .map_err(|e| cli_err(e.to_string()))?;

    config
        .add_book_and_save(&project_root, &name)
        .map_err(|e| cli_err(format!("failed to add book: {e}")))?;

    println!("Added book '{name}' to project at {}.", project_root.display());

    Ok(())
}